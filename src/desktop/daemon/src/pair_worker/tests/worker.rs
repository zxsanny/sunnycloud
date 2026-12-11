use std::sync::Arc;
use std::time::Duration;

use sc_clock::{Clock, ManualClock, SystemClock, Timestamp};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::{Fixture, LARGE, SMALL, add_pair, fixture, setup};
use crate::local_index::EntryState;
use crate::pair_worker::worker::Waiting;
use crate::pair_worker::{PairWorker, WorkerInputs, WorkerSetup};
use crate::platform_fs::fake::FakeFs;

struct Running {
    settled: mpsc::Sender<String>,
    confirmed: mpsc::UnboundedSender<Vec<String>>,
    task: JoinHandle<()>,
}

impl Fixture {
    fn start(&self) -> Running {
        self.start_with(&self.fs, &self.server, setup(self.pair_id))
    }

    fn start_with(
        &self,
        fs: &FakeFs,
        server: &Arc<super::FakeServer>,
        setup: WorkerSetup,
    ) -> Running {
        let (worker, settled, confirmed) =
            self.worker(fs, server, Arc::new(SystemClock::new()), setup);
        Running {
            settled,
            confirmed,
            task: tokio::spawn(worker.run()),
        }
    }

    #[allow(clippy::type_complexity)]
    fn worker(
        &self,
        fs: &FakeFs,
        server: &Arc<super::FakeServer>,
        clock: Arc<dyn Clock>,
        setup: WorkerSetup,
    ) -> (
        PairWorker<FakeFs, super::FakeServer>,
        mpsc::Sender<String>,
        mpsc::UnboundedSender<Vec<String>>,
    ) {
        let (settled, settled_rx) = mpsc::channel(16);
        let (confirmed, confirmed_rx) = mpsc::unbounded_channel();
        let worker = PairWorker::new(
            Arc::new(fs.clone()),
            Arc::clone(server),
            Arc::clone(&self.index),
            Arc::clone(&self.guard),
            clock,
            setup,
            WorkerInputs {
                settled: settled_rx,
                confirmed: confirmed_rx,
                link: Arc::clone(&self.link),
            },
        );
        (worker, settled, confirmed)
    }
}

impl Running {
    async fn settle(&self, path: &str) {
        self.settled.send(path.to_owned()).await.expect("running");
    }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let waiting = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    if tokio::time::timeout(Duration::from_secs(20), waiting)
        .await
        .is_err()
    {
        panic!("never happened: {what}");
    }
}

#[test]
fn a_delete_that_is_due_does_not_wake_the_worker_while_changes_wait_for_a_retry() {
    // Arrange
    let start = SystemClock::new().monotonic();
    let at = |seconds| start.checked_add(Duration::from_secs(seconds));
    let mut waiting = Waiting::default();

    // Act
    let idle = waiting.due();
    waiting.gone_at = at(1);
    let deletes_only = waiting.due();
    waiting.changes_at = at(30);

    // Assert
    assert_eq!(idle, None);
    assert_eq!(deletes_only, at(1));
    assert_eq!(waiting.due(), at(30));
}

#[tokio::test]
async fn a_locked_file_is_tried_again_at_growing_intervals_and_is_never_a_delete() {
    // Arrange
    let fx = fixture();
    let node = fx.synced_file("doc", SMALL);
    fx.fs.edit_file("doc", LARGE, 7);
    fx.fs.lock_file("doc");
    fx.fs.add_file("other", SMALL);
    let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(0)));
    let (worker, _settled, _confirmed) = fx.worker(
        &fx.fs,
        &fx.server,
        Arc::clone(&clock) as Arc<dyn Clock>,
        setup(fx.pair_id),
    );
    let mut waiting = Waiting::default();
    waiting.changes = ["doc", "other"].map(str::to_owned).into();

    // Act
    let mut gaps = Vec::new();
    worker.changes_pass(&mut waiting).await;
    let first_calls = fx.server.calls();
    while let Some(at) = waiting.locked_at {
        assert_eq!(waiting.due(), Some(at), "nothing else wakes the worker");
        let gap = at.saturating_duration_since(clock.monotonic());
        gaps.push(gap.as_millis());
        if gaps.len() == 5 {
            fx.fs.unlock_file("doc");
        }
        clock.tick(gap);
        worker.try_locked(&mut waiting);
        worker.changes_pass(&mut waiting).await;
    }

    // Assert
    assert_eq!(
        first_calls,
        ["stage other", "commit 1"],
        "nothing else waits"
    );
    assert_eq!(gaps, [50, 100, 200, 200, 200]);
    assert_eq!(fx.fs.opened().iter().filter(|p| *p == "doc").count(), 6);
    let calls = fx.server.calls();
    assert!(
        calls.iter().all(|call| !call.starts_with("delete")),
        "{calls:?}"
    );
    assert!(fx.server.node(node).is_some());
    fx.assert_synced("doc");
}

#[tokio::test]
async fn changes_made_offline_are_sent_once_when_the_server_is_back() {
    // Arrange
    let fx = fixture();
    fx.server.set_offline(true);
    let running = fx.start();

    // Act
    fx.fs.add_file("small", SMALL);
    fx.fs.add_file("big", LARGE);
    running.settle("small").await;
    running.settle("big").await;
    let state = |path: &str| fx.entry(path).map(|e| e.state);
    until("the files are queued", || {
        state("small") == Some(EntryState::Dirty) || state("big") == Some(EntryState::Dirty)
    })
    .await;
    fx.server.set_offline(false);
    until("both are synced", || {
        state("small") == Some(EntryState::Synced) && state("big") == Some(EntryState::Synced)
    })
    .await;

    // Assert
    assert_eq!(fx.server.names(), ["big", "small"]);
    fx.assert_synced("small");
    fx.assert_synced("big");
}

#[tokio::test]
async fn unfinished_work_continues_after_a_restart_without_a_hint() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("doc", LARGE);
    fx.server.set_offline(true);
    fx.try_changes(&["doc"]).await.expect_err("offline");
    fx.server.set_offline(false);

    // Act
    let _running = fx.start();

    // Assert
    until("the file is synced", || {
        fx.entry("doc").expect("entry").state == EntryState::Synced
    })
    .await;
    fx.assert_synced("doc");
}

#[tokio::test]
async fn a_panic_delays_only_its_own_pair() {
    // Arrange
    let fx = fixture();
    let (other_fs, other_pair) = add_pair(&fx.index, false, fx.top);
    let other_server = Arc::new(super::FakeServer::default());
    fx.server.panic_times(u32::MAX);
    let failing = fx.start();
    let healthy = fx.start_with(&other_fs, &other_server, setup(other_pair));

    // Act
    fx.fs.add_file("doc", LARGE);
    other_fs.add_file("other", LARGE);
    failing.settle("doc").await;
    healthy.settle("other").await;
    until("the other pair syncs", || other_server.names() == ["other"]).await;
    let while_failing = fx.server.names();
    fx.server.panic_times(1);
    until("the failing pair recovers", || fx.server.names() == ["doc"]).await;

    // Assert
    assert!(while_failing.is_empty());
    assert!(!failing.task.is_finished());
}

#[tokio::test]
async fn deletes_are_collected_and_confirmed_ones_are_sent() {
    // Arrange
    let fx = fixture();
    for path in ["a", "b", "held"] {
        fx.synced_file(path, SMALL);
        fx.fs.remove(path);
    }
    let running = fx.start();

    // Act
    running.settle("a").await;
    running.settle("b").await;
    until("the settled ones are deleted", || {
        fx.server.names() == ["held"]
    })
    .await;
    running
        .confirmed
        .send(vec!["held".to_owned()])
        .expect("running");
    until("the confirmed one is deleted", || {
        fx.server.names().is_empty()
    })
    .await;
    let calls = fx.server.calls();
    drop(running.settled);
    running.task.await.expect("ends with its sender");

    // Assert
    assert_eq!(
        calls,
        [
            "delete a with base",
            "delete b with base",
            "delete held with base"
        ]
    );
}

#[tokio::test]
async fn a_folder_that_was_gone_in_one_pass_is_recognised_in_the_next() {
    // Arrange: a disk that does not keep ids
    let fx = fixture();
    let node = fx.synced_folder("d");
    fx.synced_file("d/x", SMALL);
    fx.fs.rename("d", "e");
    fx.fs.forget_ids("e");
    fx.fs.add_file("first", SMALL);
    let setup = WorkerSetup {
        delete_quiet: Duration::from_secs(60),
        ..setup(fx.pair_id)
    };
    let running = fx.start_with(&fx.fs, &fx.server, setup);

    // Act
    for path in ["d", "first"] {
        running.settle(path).await;
    }
    let is_synced = |path| {
        fx.entry(path)
            .is_some_and(|e| e.state == EntryState::Synced)
    };
    until("the first pass", || is_synced("first")).await;
    running.settle("e").await;
    until("the move", || is_synced("e")).await;

    // Assert
    assert_eq!(fx.entry("e").expect("entry").node_id, Some(node));
    assert_eq!(fx.entry("d"), None);
    running.task.abort();
}
