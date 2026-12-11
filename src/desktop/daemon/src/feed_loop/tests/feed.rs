use ipc_schema::HoldDecision;

use super::*;
use crate::delete_guard::Resolution;
use crate::local_index::PairState;
use crate::pair_worker::tests::poll::Gate;

const MANY: usize = 200;

/// AC-1, AC-2.
#[tokio::test]
async fn every_row_reaches_the_pairs_it_belongs_to_with_one_poll_and_one_cursor() {
    // Arrange
    let mut c = computer().await;
    let moving: Vec<_> = (0..40)
        .map(|i| {
            c.a.synced_file(&format!("moves {i}"), format!("{i}").as_bytes())
        })
        .collect();
    c.is_up_to_date();
    for i in 0..60 {
        c.server.add_file(c.a.top, &format!("new {i}"), SMALL);
        c.server.add_file(c.b.top, &format!("other {i}"), LARGE);
        c.server.add_file(ROOT, &format!("in no pair {i}"), SMALL);
    }
    for (i, node) in moving.iter().enumerate() {
        c.server.relocate(*node, c.b.top, &format!("moved {i}"));
    }

    // Act
    c.start();
    c.settles().await;

    // Assert
    assert_eq!((files(&c.a).len(), files(&c.b).len()), (60, 100));
    assert_eq!(files(&c.b)["moved 7"], b"7");
    assert_eq!(c.a.fs.trashed().len(), 40);
    assert!(c.b.fs.trashed().is_empty());
    assert_eq!(c.server.polls().most_at_once, 1);
    assert_eq!(
        c.server.calls().iter().filter(|c| *c != "download").count(),
        0
    );
}

#[tokio::test]
async fn a_long_download_holds_up_neither_the_other_pair_nor_the_news() {
    // Arrange
    let mut c = computer().await;
    let mine = c.a.synced_file("mine", SMALL);
    c.is_up_to_date();
    let (long, _) = c.server.add_file(c.a.top, "long", LARGE);
    c.server.set_gate(Gate::HoldsNext);
    c.start();
    until("the download began", || c.server.holds_a_download()).await;

    // Act
    c.server.edit(long, b"newer");
    c.server.remove(mine);
    c.server.add_file(c.b.top, "other", SMALL);
    until("the other pair goes on", || files(&c.b).len() == 1).await;
    let during = files(&c.a);
    c.server.set_gate(Gate::Open);
    c.settles().await;

    // Assert
    assert_eq!(during.keys().collect::<Vec<_>>(), ["mine"]);
    assert_eq!(files(&c.a)["long"], b"newer");
    assert_eq!(files(&c.a).len(), 1);
}

/// The row is older than the upload, and the feed was read again before the download ended.
#[tokio::test]
async fn a_file_sent_during_the_download_of_an_older_version_is_not_replaced() {
    // Arrange
    let mut c = computer().await;
    let node = c.a.synced_file("a", SMALL);
    c.is_up_to_date();
    c.server.edit(node, b"theirs");
    c.server.set_gate(Gate::HoldsNext);
    c.start();
    until("the download began", || c.server.holds_a_download()).await;

    // Act
    c.a.fs.edit_file("a", b"mine", 7);
    c.a.changes(&["a"]).await;
    let sent = c.server.polls().answered;
    until("the feed was read again", || {
        c.server.polls().answered > sent + 2
    })
    .await;
    c.server.set_gate(Gate::Open);
    c.settles().await;

    // Assert
    let expected = [
        ("a", b"mine".to_vec()),
        ("a (conflict)", b"theirs".to_vec()),
    ];
    assert_eq!(
        files(&c.a),
        expected.map(|(path, data)| (path.to_owned(), data)).into()
    );
    let downloads = c
        .server
        .calls()
        .iter()
        .filter(|call| *call == "download")
        .count();
    assert_eq!(
        downloads, 2,
        "the old version and the conflict copy, not the own file"
    );
}

#[tokio::test]
async fn a_resumed_pair_gets_what_it_missed_at_once() {
    // Arrange
    let mut c = computer().await;
    let set = |state| c.a.index.set_pair_state(c.a.pair_id, state, None);
    set(PairState::Paused).expect("paused");
    c.server.add_file(c.a.top, "a", SMALL);
    c.server.add_file(c.b.top, "b", SMALL);
    c.start();
    until("the other pair goes on", || files(&c.b).len() == 1).await;
    let while_paused = files(&c.a).len();

    // Act
    let set = |state| c.a.index.set_pair_state(c.a.pair_id, state, None);
    set(PairState::Active).expect("resumed");
    c.pairs.wake(c.a.pair_id);
    c.settles().await;

    // Assert
    assert_eq!(while_paused, 0);
}

#[tokio::test]
async fn many_deletes_wait_until_the_user_confirms_them() {
    // Arrange
    let mut c = computer().await;
    let nodes: Vec<_> = (0..MANY)
        .map(|i| c.a.synced_file(&format!("{i}"), SMALL))
        .collect();
    c.is_up_to_date();
    nodes.iter().for_each(|node| c.server.remove(*node));
    let state = |c: &Computer| {
        let pair = c.a.index.get_pair(c.a.pair_id).expect("index");
        pair.expect("pair").state
    };

    // Act
    c.start();
    until("held", || state(&c) == PairState::HoldMassDelete).await;
    let while_held = files(&c.a).len();
    let resolved = c.a.guard.resolve(c.a.pair_id, HoldDecision::ConfirmDeletes);
    let Resolution::Release(deletes) = resolved.expect("resolved") else {
        panic!("confirmed");
    };
    c.pairs.confirm(c.a.pair_id, deletes.remote);
    // A run that comes before the end of the hold does not use the confirmation up.
    sleep(Duration::from_millis(50)).await;
    let before_the_end = files(&c.a).len();
    c.a.guard.end_hold(c.a.pair_id).expect("ended");
    c.pairs.wake(c.a.pair_id);
    c.settles().await;

    // Assert
    assert_eq!((while_held, before_the_end), (MANY, MANY));
    assert_eq!(c.a.fs.trashed().len(), MANY);
    assert_eq!(state(&c), PairState::Active);
}

#[tokio::test]
async fn a_file_that_could_not_be_replaced_is_tried_again_without_news() {
    // Arrange
    let mut c = computer().await;
    let node = c.a.synced_file("a", SMALL);
    c.is_up_to_date();
    c.server.edit(node, b"theirs");
    c.a.fs.lock_file("a");
    c.start();
    until("the row is read", || c.cursor() == Some(c.server.head())).await;

    // Act
    c.a.fs.unlock_file("a");
    c.settles().await;

    // Assert
    assert_eq!(files(&c.a)["a"], b"theirs");
}
