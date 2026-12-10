use std::sync::Arc;
use std::time::Duration;

use sc_clock::{ManualClock, MonotonicInstant, Timestamp};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};

use super::{Fixture, fixture, fixture_on};
use crate::local_changes::front::StartWatch;
use crate::local_changes::watcher::{Mailbox, WatchFault};
use crate::local_changes::{Degraded, FrontSetup, FrontStatus, LocalChanges, Rules, notice_wakes};
use crate::local_index::{Entry, EntryState};
use crate::platform_fs::fake::FakeFs;
use crate::platform_fs::{EntryKind, PlatformFs};

const SECOND: Duration = Duration::from_secs(1);
const INTERVAL: Duration = Duration::from_secs(900);
const GAP: Duration = Duration::from_secs(60);

struct Running {
    clock: Arc<ManualClock>,
    mailbox: Mailbox,
    rules: watch::Sender<Arc<Rules>>,
    settled: mpsc::Receiver<String>,
    status: watch::Receiver<FrontStatus>,
}

fn silent_watch(_: &std::path::Path, _: Mailbox) -> Result<Box<dyn Send>, WatchFault> {
    Ok(Box::new(()))
}

fn start(f: &Fixture, start_watch: StartWatch) -> Running {
    let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(0)));
    let (rules, rules_in) =
        watch::channel(Arc::new(Rules::parse("*.log\n", false).expect("rules")));
    let (resumed, resumed_in) = watch::channel::<Option<MonotonicInstant>>(None);
    let (settled, settled_out) = mpsc::channel(64);
    let mailbox = Mailbox::default();
    let front: LocalChanges<FakeFs> = LocalChanges::new(
        Arc::new(f.fs.clone()),
        Arc::clone(&f.index),
        clock.clone(),
        FrontSetup {
            pair_id: f.pair_id,
            root: "/pair".into(),
            settle: 2 * SECOND,
            rescan_interval: INTERVAL,
        },
        rules_in,
        resumed_in,
        settled,
    )
    .with_watch(start_watch, mailbox.clone());
    let status = front.status();
    tokio::spawn(front.run());
    tokio::spawn(notice_wakes(clock.clone(), GAP, resumed));
    Running {
        clock,
        mailbox,
        rules,
        settled: settled_out,
        status,
    }
}

impl Running {
    async fn rescans(&mut self, count: u64) {
        timeout(5 * SECOND, self.status.wait_for(|s| s.rescans >= count))
            .await
            .expect("no rescan came")
            .expect("the front end runs");
        self.idle().await;
        assert_eq!(self.status.borrow().rescans, count, "too many rescans");
    }

    /// Real time for the tasks to do whatever they would do now.
    async fn idle(&self) {
        sleep(Duration::from_millis(60)).await;
    }

    async fn tick(&self, by: Duration) {
        self.clock.tick(by);
        self.idle().await;
    }

    fn settled(&mut self) -> Vec<String> {
        let mut paths: Vec<String> = std::iter::from_fn(|| self.settled.try_recv().ok()).collect();
        paths.sort();
        paths
    }
}

#[tokio::test]
async fn each_trigger_brings_one_rescan_and_each_finds_a_change_nobody_reported() {
    // Arrange
    let f = fixture();
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act, Assert: the interval
    f.fs.add_file("by-interval", b"x");
    for _ in 0..30 {
        run.tick(INTERVAL / 30).await;
    }
    run.rescans(2).await;
    run.tick(2 * SECOND).await;
    assert_eq!(run.settled(), ["by-interval"]);

    // A sleep of 30 minutes, which is longer than the interval too
    f.fs.add_file("by-wake", b"x");
    run.tick(Duration::from_secs(1800)).await;
    run.rescans(3).await;
    run.tick(2 * SECOND).await;
    assert!(run.settled().contains(&"by-wake".to_owned()));

    // A sleep shorter than the interval
    run.tick(Duration::from_secs(300)).await;
    run.rescans(4).await;

    // Lost events, then a watcher error
    run.mailbox.lost_events();
    run.rescans(5).await;
    f.fs.add_file("by-error", b"x");
    run.mailbox.fault(WatchFault::Failed);
    run.rescans(6).await;
    assert_eq!(run.status.borrow().degraded, None, "one error is survived");
    run.tick(2 * SECOND).await;
    assert!(run.settled().contains(&"by-error".to_owned()));
}

#[tokio::test]
async fn a_hint_is_released_after_the_settle_time_and_an_excluded_one_never() {
    // Arrange
    let f = fixture();
    f.fs.add_file("a.txt", b"1");
    f.fs.add_file("kept.log", b"1");
    for path in ["a.txt", "kept.log"] {
        f.index_path(path, EntryState::Synced);
    }
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act
    f.fs.edit_file("a.txt", b"22", 9);
    f.fs.edit_file("kept.log", b"22", 9);
    run.mailbox.hint("a.txt".into());
    run.mailbox.hint("kept.log".into());
    run.idle().await;
    run.tick(SECOND).await;
    let early = run.settled();
    run.tick(SECOND).await;
    let after = run.settled();
    run.rules
        .send_replace(Arc::new(Rules::parse("a.txt\n", false).expect("rules")));
    run.rescans(2).await;
    run.tick(2 * SECOND).await;

    // Assert
    assert!(early.is_empty(), "{early:?}");
    assert_eq!(after, ["a.txt"]);
    assert_eq!(run.settled(), ["kept.log"], "new rules apply at once");
}

#[tokio::test]
async fn the_list_of_skipped_files_follows_the_disk_between_rescans() {
    // Arrange
    let f = fixture();
    f.fs.add_file("a.txt", b"1");
    f.index_path("a.txt", EntryState::Synced);
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act
    let mut listed = Vec::new();
    for kind in [EntryKind::Placeholder, EntryKind::File] {
        f.fs.set_kind("a.txt", kind);
        run.mailbox.hint("a.txt".into());
        run.idle().await;
        let skipped = Arc::clone(&run.status.borrow().skipped);
        listed.push(skipped.keys().cloned().collect::<Vec<_>>());
    }

    // Assert
    assert_eq!(listed, [vec!["a.txt".to_owned()], vec![]]);
}

#[tokio::test]
async fn names_no_server_accepts_are_listed_until_they_are_renamed() {
    // Arrange
    let f = fixture();
    f.fs.add_file("a\u{7}b", b"1");
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;
    let rejected = |run: &Running| {
        run.status
            .borrow()
            .rejected
            .iter()
            .cloned()
            .collect::<Vec<_>>()
    };
    let by_rescan = rejected(&run);

    // Act
    f.fs.add_file("c\u{202E}d", b"1");
    f.fs.rename("a\u{7}b", "ab");
    for path in ["c\u{202E}d", "a\u{7}b", "ab"] {
        run.mailbox.hint(path.into());
    }
    run.idle().await;
    let by_hint = rejected(&run);
    run.tick(2 * SECOND).await;

    // Assert
    assert_eq!(by_rescan, ["a\u{7}b"]);
    assert_eq!(by_hint, ["c\u{202E}d"]);
    assert_eq!(run.settled(), ["ab"]);
}

#[tokio::test]
async fn a_hint_about_a_known_folder_is_dropped() {
    // Arrange
    let f = fixture();
    f.fs.add_dir("d");
    f.index_path("d", EntryState::Synced);
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act
    run.mailbox.hint("d".into());
    run.idle().await;
    run.tick(2 * SECOND).await;

    // Assert
    assert!(run.settled().is_empty());
}

#[tokio::test]
async fn files_already_in_a_new_folder_are_found_without_events_of_their_own() {
    // Arrange
    let f = fixture();
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act
    for dir in ["new", "new/sub"] {
        f.fs.add_dir(dir);
    }
    f.fs.add_file("new/sub/a.txt", b"x");
    run.mailbox.hint("new".into());
    run.idle().await;
    run.tick(2 * SECOND).await;
    run.tick(2 * SECOND).await;

    // Assert
    assert_eq!(run.settled(), ["new", "new/sub", "new/sub/a.txt"]);
    assert_eq!(run.status.borrow().rescans, 1);
}

#[tokio::test]
async fn a_renamed_folder_is_reported_and_its_known_files_are_not() {
    for (case_insensitive, to) in [(false, "e"), (true, "D")] {
        // Arrange
        let f = fixture_on(case_insensitive);
        f.fs.add_dir("d");
        f.fs.add_file("d/known", b"x");
        for path in ["d", "d/known"] {
            f.index_path(path, EntryState::Synced);
        }
        let mut run = start(&f, silent_watch);
        run.rescans(1).await;

        // Act: the second file came without an event
        f.fs.rename("d", to);
        f.fs.add_file(&format!("{to}/new"), b"x");
        run.mailbox.hint(to.into());
        run.idle().await;
        run.tick(2 * SECOND).await;
        let first = run.settled();
        let entry = f.index.get_entry(f.pair_id, "d").expect("entry");
        let moved = Entry {
            rel_path: to.into(),
            ..entry.expect("entry")
        };
        f.index.move_entry("d", &moved).expect("the pair worker");
        run.tick(2 * SECOND).await;
        run.tick(2 * SECOND).await;

        // Assert
        assert_eq!(first, [to]);
        assert_eq!(run.settled(), [format!("{to}/new")]);
    }
}

#[tokio::test]
async fn a_pair_without_a_watcher_says_why_and_still_finds_changes() {
    fn limit(_: &std::path::Path, _: Mailbox) -> Result<Box<dyn Send>, WatchFault> {
        Err(WatchFault::Limit)
    }
    for (start_watch, network, expected) in [
        (limit as StartWatch, false, Degraded::WatchLimit),
        (silent_watch, true, Degraded::NetworkShare),
    ] {
        // Arrange
        let f = fixture();
        f.fs.set_network(network);
        let mut run = start(&f, start_watch);
        run.rescans(1).await;

        // Act
        f.fs.add_file("a.txt", b"x");
        run.tick(INTERVAL).await;
        run.rescans(2).await;
        run.tick(2 * SECOND).await;

        // Assert
        assert_eq!(run.status.borrow().degraded, Some(expected));
        assert_eq!(run.settled(), ["a.txt"]);
    }
}

#[tokio::test]
async fn a_watcher_that_keeps_failing_is_given_up_until_the_next_interval() {
    // Arrange
    let f = fixture();
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act
    run.mailbox.fault(WatchFault::Failed);
    run.rescans(2).await;
    run.mailbox.fault(WatchFault::Failed);
    run.rescans(3).await;
    let given_up = run.status.borrow().degraded;
    run.tick(INTERVAL).await;
    run.rescans(4).await;

    // Assert
    assert_eq!(given_up, Some(Degraded::WatcherFailed));
    assert_eq!(run.status.borrow().degraded, None);
}

#[tokio::test]
async fn a_deleted_file_is_released_as_a_change_too() {
    // Arrange
    let f = fixture();
    f.fs.add_file("a.txt", b"1");
    f.index_path("a.txt", EntryState::Synced);
    let mut run = start(&f, silent_watch);
    run.rescans(1).await;

    // Act
    let root = f.fs.open_root("/pair".as_ref()).expect("root");
    f.fs.trash(&root, "a.txt").expect("remove");
    run.mailbox.hint("a.txt".into());
    run.idle().await;
    run.tick(2 * SECOND).await;

    // Assert
    assert_eq!(run.settled(), ["a.txt"]);
}
