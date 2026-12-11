//! The feed cannot say what changed (AC-5, AC-41, D25).

use super::*;
use crate::local_index::{MergeKind, PairState};

impl Computer {
    fn owed(&self) -> [Option<MergeKind>; 2] {
        [&self.a, &self.b].map(|pair| {
            let found = pair.index.get_pair(pair.pair_id).expect("index");
            found.expect("pair").merge_owed
        })
    }
}

/// Files in both pairs; then one of each was deleted elsewhere while this computer was off.
async fn deleted_elsewhere() -> Computer {
    let c = computer().await;
    for pair in [&c.a, &c.b] {
        pair.synced_file("stays", SMALL);
        pair.synced_file("deleted", SMALL);
    }
    c.is_up_to_date();
    for pair in [&c.a, &c.b] {
        let node = pair.entry("deleted").and_then(|entry| entry.node_id);
        c.server.remove(node.expect("node"));
    }
    c
}

#[tokio::test]
async fn after_a_long_absence_files_deleted_elsewhere_go_to_the_trash() {
    // Arrange
    let mut c = deleted_elsewhere().await;
    c.server.purge();

    // Act
    c.start();
    c.settles().await;

    // Assert
    for pair in [&c.a, &c.b] {
        assert_eq!(files(pair).keys().collect::<Vec<_>>(), ["stays"]);
        assert_eq!(pair.fs.trashed(), ["deleted"]);
    }
    assert_eq!(c.owed(), [None; 2]);
    assert_eq!(c.rescans.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn after_a_restore_nothing_is_deleted() {
    // Arrange
    let mut c = computer().await;
    let backup = c.server.backup();
    c.a.synced_file("a", SMALL);
    c.b.synced_file("b", SMALL);
    c.is_up_to_date();
    c.server.restore(backup);

    // Act
    c.start();
    until("both are merged", || c.rescans.load(Ordering::Relaxed) == 2).await;
    until("the feed goes on", || c.cursor() == Some(c.server.head())).await;

    // Assert
    assert_eq!([files(&c.a).len(), files(&c.b).len()], [1; 2]);
    assert!(c.a.fs.trashed().is_empty() && c.b.fs.trashed().is_empty());
    assert_eq!(c.owed(), [None; 2]);
    let calls = c.server.calls();
    assert!(calls.iter().all(|call| !call.starts_with("delete")));
}

#[tokio::test]
async fn a_cursor_the_server_refuses_for_another_reason_deletes_nothing_either() {
    for cursor in [Cursor::new(0, 9_999), Cursor::new(7, 0)] {
        // Arrange
        let mut c = deleted_elsewhere().await;
        c.a.index.set_cursor(cursor).expect("cursor");

        // Act
        c.start();
        until("both are merged", || c.rescans.load(Ordering::Relaxed) == 2).await;
        until("the feed goes on", || c.cursor() == Some(c.server.head())).await;

        // Assert
        assert_eq!(files(&c.a).len(), 2, "{cursor}");
        assert!(c.a.fs.trashed().is_empty(), "{cursor}");
    }
}

/// The new cursor is stored with the merges that are owed, so a stop between the two forgets nothing.
#[tokio::test]
async fn a_merge_that_cannot_be_done_now_stays_owed_over_a_restart() {
    // Arrange
    let mut c = deleted_elsewhere().await;
    c.server.purge();
    let set = |c: &Computer, state| {
        let set = c.b.index.set_pair_state(c.b.pair_id, state, None);
        set.expect("state");
    };
    set(&c, PairState::Paused);
    c.server.break_listing_after(Some(0));

    // Act
    c.start();
    until("the merges are owed", || {
        c.owed() == [Some(MergeKind::FollowDeletes); 2]
    })
    .await;
    let cursor = c.cursor();
    c.kill().await;
    c.server.break_listing_after(None);
    c.start();
    until("the first pair is merged", || c.owed()[0].is_none()).await;
    let paused = (c.owed()[1], files(&c.b).len());
    set(&c, PairState::Active);
    c.pairs.wake(c.b.pair_id);
    c.settles().await;

    // Assert
    assert_eq!(cursor, Some(c.server.head()));
    assert_eq!(paused, (Some(MergeKind::FollowDeletes), 2));
    assert_eq!(c.b.fs.trashed(), ["deleted"]);
}

#[tokio::test]
async fn without_a_cursor_every_pair_is_merged() {
    // Arrange
    let mut c = without_cursor().await;
    c.server.add_file(c.a.top, "both", SMALL);
    c.a.fs.add_file("both", SMALL);
    c.server.add_file(c.b.top, "there", SMALL);

    // Act
    c.start();
    c.settles().await;

    // Assert
    assert_eq!(c.server.calls(), ["download"]);
    let rescans = || c.rescans.load(Ordering::Relaxed);
    until("both are looked through", || rescans() == 2).await;
}
