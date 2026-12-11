//! The lists of files and their counters (AC-9).

use std::collections::{BTreeMap, BTreeSet};

use super::super::lists::{counts, page, problems};
use super::*;
use crate::local_changes::FrontStatus;
use crate::local_index::{Entry, EntryState, Problem};
use crate::platform_fs::FileId;

/// The window refuses a longer line.
const FRAME: usize = 1024 * 1024;

pub(super) fn refuse<F>(daemon: &Daemon<F>, pair: PairId, path: &str) {
    store(daemon, pair, path, Some(Problem::QuotaExceeded));
}

fn store<F>(daemon: &Daemon<F>, pair: PairId, path: &str, problem: Option<Problem>) {
    let entry = Entry {
        pair_id: pair.0,
        rel_path: path.to_owned(),
        node_id: None,
        revision_id: None,
        content_hash: None,
        size: 0,
        mtime_ns: 0,
        file_id: FileId {
            volume: 1,
            index: 1,
        },
        state: EntryState::Dirty,
        settle_until: None,
        escaped_from: None,
        staged_key: None,
        problem,
    };
    daemon.index.upsert_entries(&[entry]).expect("stored");
}

#[tokio::test]
async fn every_file_that_cannot_be_synced_is_listed_once_with_its_reason() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    store(&daemon, pair, "fine", None);
    store(&daemon, pair, "huge", Some(Problem::SizeTooLarge));
    store(&daemon, pair, "kept", Some(Problem::TrashUnavailable));
    store(&daemon, pair, "odd", Some(Problem::Refused));
    store(&daemon, pair, "both", Some(Problem::InvalidName));
    store(&daemon, pair, "renamed", None);
    let rejected = ["both", "bad\u{7}name", "renamed"].map(str::to_owned);
    let front = FrontStatus {
        rejected: Arc::new(BTreeSet::from(rejected)),
        ..FrontStatus::default()
    };

    // Act
    let listed = problems(&daemon.index, pair.0, &front).expect("list");
    let count = counts(&daemon.index, pair.0, &front)
        .expect("counts")
        .problems;

    // Assert
    let found: Vec<_> = listed
        .values()
        .map(|entry| (entry.rel_path.as_str(), entry.reason))
        .collect();
    let expected = [
        ("bad\u{7}name", ProblemReason::InvalidName),
        ("both", ProblemReason::InvalidName),
        ("huge", ProblemReason::SizeTooLarge),
        ("kept", ProblemReason::TrashUnavailable),
        ("odd", ProblemReason::Other),
        ("renamed", ProblemReason::InvalidName),
    ];
    assert_eq!(found, expected);
    assert_eq!(count, 6);
}

#[tokio::test]
async fn a_name_on_disk_that_no_server_accepts_is_counted_and_listed() {
    // Arrange
    let daemon = daemon().await;
    let root = daemon.folder("root");
    write(&root, "bad\u{7}name", "content");
    std::os::unix::fs::symlink("/", Path::new(&root).join("a link")).expect("link");
    daemon.start_feed();

    // Act
    daemon.pair("root").await;
    until("the scan is done", async || {
        let status = daemon.status().await;
        (status.problem_count, status.skipped_count) == (1, 1)
    })
    .await;
    let problems = daemon.control.list_problems(every_pair()).await;
    let skipped = daemon.control.list_skipped(every_pair()).await;

    // Assert
    let problems = problems.expect("problems").items;
    assert_eq!(problems[0].rel_path, "bad\u{7}name");
    assert_eq!(problems[0].reason, ProblemReason::InvalidName);
    let skipped = skipped.expect("skipped").items;
    assert_eq!(skipped[0].rel_path, "a link");
    assert_eq!(skipped[0].reason, SkipReason::Symlink);
}

#[tokio::test]
async fn the_pages_of_all_pairs_hold_every_file_once_also_when_one_goes_meanwhile() {
    // Arrange
    let daemon = daemon().await;
    let pairs = [daemon.pair("one").await, daemon.pair("two").await];
    let (control, mut expected) = (&daemon.control, BTreeSet::new());
    for pair in pairs {
        // Control characters take six bytes each in JSON.
        for n in 0..700 {
            let path = format!("{}/{n}", "\u{1}".repeat(200));
            refuse(&daemon, pair, &path);
            expected.insert((pair.0, path));
        }
    }

    // Act
    let (mut found, mut params, mut pages) = (Vec::new(), every_pair(), 0);
    loop {
        let page = control.list_problems(params.clone()).await.expect("page");
        let frame = serde_json::to_vec(&page).expect("JSON").len();
        assert!(frame < FRAME, "{frame} bytes");
        let last = page.items.last().expect("no page is empty").clone();
        found.extend(page.items.into_iter().map(|e| (e.pair_id.0, e.rel_path)));
        pages += 1;
        let Some(next) = page.next else { break };
        params.page = Some(next);
        // The place where the next page begins is gone.
        let solved = daemon.index.remove_entry(last.pair_id.0, &last.rel_path);
        solved.expect("removed");
    }

    // Assert
    assert!(pages > 2, "{pages} pages");
    assert_eq!(found.len(), expected.len(), "none twice");
    assert_eq!(BTreeSet::from_iter(found), expected);
}

#[tokio::test]
async fn a_file_under_another_name_is_listed_with_both() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    store(&daemon, pair, "docs/fine", None);
    store(&daemon, pair, "docs/con_", None);
    let entry = daemon.index.get_entry(pair.0, "docs/con_");
    let entry = Entry {
        escaped_from: Some("con".to_owned()),
        ..entry.expect("index").expect("entry")
    };
    daemon.index.upsert_entries(&[entry]).expect("stored");

    // Act
    let listed = daemon.control.list_escaped(every_pair()).await;

    // Assert
    let expected = EscapedEntry {
        pair_id: pair,
        original_name: "con".to_owned(),
        saved_name: "con_".to_owned(),
        rel_path: "docs/con_".to_owned(),
    };
    assert_eq!(listed.expect("a page").items, [expected]);
    assert_eq!(daemon.status().await.escaped_count, 1);
}

#[test]
fn a_page_holds_at_least_one_file_and_a_foreign_token_is_refused() {
    // Arrange
    let long = "x".repeat(FRAME);
    let list = || {
        BTreeMap::from([
            ((1, "a".to_owned()), long.clone()),
            ((1, "b".to_owned()), long.clone()),
        ])
    };
    let foreign = PageToken("7".to_owned());

    // Act
    let (items, next) = page(list(), None).expect("a page");
    let (rest, end) = page(list(), next.as_ref()).expect("a page");
    let refused = page(list(), Some(&foreign));

    // Assert
    assert_eq!((items.len(), rest.len()), (1, 1));
    assert_eq!(end, None);
    assert!(refused.is_none());
}
