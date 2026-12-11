//! The device was away for longer than the server keeps deletes (AC-7, NFT-RES-08).

use super::*;

const MANY: usize = 200;

/// Synced files; then the others deleted `deleted` and `edited` and gave `folder` another name.
fn away() -> Device {
    let mut a = device();
    let nodes = ["deleted", "edited"].map(|path| a.fx.synced_file(path, SMALL));
    let folder = a.fx.synced_folder("folder");
    a.fx.synced_file("folder/kept", LARGE);
    a.fx.fs.edit_file("edited", b"mine", 7);
    a.fx.fs.add_file("new", b"new");
    for node in nodes {
        a.fx.server.remove(node);
    }
    a.fx.server.relocate(folder, ROOT, "renamed");
    a.owes(MergeKind::FollowDeletes);
    a
}

#[tokio::test]
async fn files_deleted_elsewhere_go_to_the_trash_and_the_own_changes_are_sent() {
    // Arrange
    let mut a = away();

    // Act
    a.settle().await;

    // Assert
    let expected = files(&[
        ("edited", b"mine"),
        ("new", b"new"),
        ("renamed/kept", LARGE),
    ]);
    assert_eq!(a.contents(), expected);
    assert_eq!(a.fx.fs.trashed(), ["deleted"]);
    let names = a.fx.server.names();
    assert_eq!(names, ["edited", "kept", "new", "renamed"]);
    a.assert_no_echo().await;
}

#[tokio::test]
async fn a_listing_that_fails_deletes_nothing() {
    for pages in 0..2 {
        // Arrange
        let a = away();
        let before = a.paths();
        a.fx.server.break_listing_after(Some(pages));

        // Act
        let merged = a.try_merge().await;
        let applied = a.apply().await;

        // Assert
        let case = format!("after {pages} pages");
        assert!(merged.is_err(), "{case}");
        assert_eq!(applied.waiting, 0, "{case}");
        assert_eq!(a.paths(), before, "{case}");
    }
}

#[tokio::test]
async fn a_pair_that_owes_a_merge_after_a_restore_does_that_one_and_deletes_nothing() {
    for order in [
        [MergeKind::KeepAll, MergeKind::FollowDeletes],
        [MergeKind::FollowDeletes, MergeKind::KeepAll],
    ] {
        // Arrange
        let mut a = away();
        a.fx.index.finish_merge(a.fx.pair_id, &[]).expect("merged");
        for kind in order {
            a.owes(kind);
        }

        // Act
        a.settle().await;

        // Assert
        assert!(a.fx.fs.trashed().is_empty(), "{order:?}");
        assert!(a.paths().contains(&"deleted".to_owned()), "{order:?}");
    }
}

#[tokio::test]
async fn many_files_deleted_elsewhere_wait_for_the_user() {
    // Arrange
    let mut a = device();
    let nodes: Vec<_> = (0..MANY)
        .map(|i| a.fx.synced_file(&format!("{i}"), SMALL))
        .collect();
    nodes.iter().for_each(|node| a.fx.server.remove(*node));
    a.owes(MergeKind::FollowDeletes);

    // Act
    a.merge().await;
    a.pull().await;

    // Assert
    let pair = a.fx.index.get_pair(a.fx.pair_id).expect("index");
    assert_eq!(pair.expect("pair").state, PairState::HoldMassDelete);
    assert_eq!(a.paths().len(), MANY);
    assert!(a.fx.fs.trashed().is_empty());
}

#[tokio::test]
async fn a_file_deleted_here_is_deleted_on_the_server() {
    // Arrange
    let mut a = device();
    a.fx.synced_file("a", SMALL);
    a.fx.synced_file("gone on both sides", SMALL);
    let both = a.node_of("gone on both sides").expect("node");
    a.fx.fs.remove("a");
    a.fx.fs.remove("gone on both sides");
    a.fx.server.remove(both);
    a.owes(MergeKind::FollowDeletes);

    // Act
    a.settle().await;

    // Assert
    assert!(a.paths().is_empty());
    assert_eq!(a.fx.server.names(), Vec::<String>::new());
    assert_eq!(a.fx.entry("gone on both sides"), None);
}

#[tokio::test]
async fn a_file_the_rules_exclude_now_stays_where_it_is() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("draft.tmp", SMALL);
    a.fx.server.remove(node);
    a.owes(MergeKind::FollowDeletes);

    // Act
    a.merge().await;
    a.pull().await;

    // Assert
    assert_eq!(a.paths(), ["draft.tmp"]);
}

#[tokio::test]
async fn a_change_that_arrives_while_the_server_is_listed_wins() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("a", SMALL);
    a.owes(MergeKind::FollowDeletes);
    a.fx.index.start_merge(a.fx.pair_id).expect("started");
    a.fx.server.edit(node, b"newest");
    a.poll();
    let newest = a.fx.index.kept_rows(a.fx.pair_id).expect("rows");
    let mut listed = newest.clone();
    listed[0].item.content_hash = Some(hash_of(SMALL).file_hash);

    // Act
    let index = &a.fx.index;
    index.finish_merge(a.fx.pair_id, &listed).expect("merged");

    // Assert
    assert_eq!(index.kept_rows(a.fx.pair_id).expect("rows"), newest);
}
