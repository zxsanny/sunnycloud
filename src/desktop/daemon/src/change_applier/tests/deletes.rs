use super::*;
use crate::local_index::Problem;

#[tokio::test]
async fn a_remote_delete_goes_to_the_trash() {
    // Arrange
    let mut a = device();
    let file = a.fx.synced_file("f", SMALL);
    let folder = a.fx.synced_folder("d");
    a.fx.synced_folder("d/sub");
    a.fx.synced_file("d/sub/in", SMALL);
    a.is_up_to_date();
    a.fx.server.remove(file);
    a.fx.server.remove(folder);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.fx.fs.trashed(), ["d/sub/in", "f", "d/sub", "d"]);
    assert!(a.paths().is_empty());
    assert!(a.fx.entry("d/sub/in").is_none());
    assert_eq!(a.fx.server.calls(), Vec::<String>::new());
}

#[tokio::test]
async fn without_a_trash_the_file_stays_and_is_marked() {
    // Arrange
    let mut a = device();
    let file = a.fx.synced_file("f", SMALL);
    a.is_up_to_date();
    a.fx.server.remove(file);
    a.fx.fs.set_trash_unavailable(true);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.fx.fs.read("f").expect("file"), SMALL);
    let entry = a.fx.entry("f").expect("entry");
    assert_eq!(entry.problem, Some(Problem::TrashUnavailable));
}

#[tokio::test]
async fn a_file_another_program_holds_open_is_deleted_later_with_its_folder() {
    // Arrange
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    a.fx.synced_file("d/open", SMALL);
    a.fx.synced_file("d/other", SMALL);
    a.is_up_to_date();
    a.fx.server.remove(folder);
    a.fx.fs.lock_file("d/open");

    // Act
    let waiting = a.pull().await;
    let first = a.fx.fs.trashed();
    a.fx.fs.unlock_file("d/open");
    let left = a.apply().await.waiting;

    // Assert
    assert_eq!((waiting, left), (1, 0));
    assert_eq!(first, ["d/other"]);
    assert_eq!(a.fx.fs.trashed(), ["d/other", "d/open", "d"]);
}

#[tokio::test]
async fn a_new_file_keeps_its_folder_and_takes_it_to_the_server_again() {
    // Arrange
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    a.fx.synced_file("d/old", SMALL);
    a.is_up_to_date();
    a.fx.server.remove(folder);
    a.fx.fs.add_file("d/new", LARGE);

    // Act
    let waiting = a.pull().await;
    a.fx.changes(&["d/new"]).await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["d", "d/new"]);
    let made = a.node_of("d").expect("a new folder");
    assert_ne!(made, folder);
    a.fx.assert_synced("d/new");
}

#[tokio::test]
async fn an_edited_file_keeps_its_folder_until_the_edit_is_sent() {
    // Arrange
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    a.fx.synced_file("d/edited", SMALL);
    a.is_up_to_date();
    a.fx.server.remove(folder);
    a.fx.fs.edit_file("d/edited", LARGE, 7);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 1);
    assert_eq!(a.paths(), ["d", "d/edited"]);
    assert_eq!(a.node_of("d"), Some(folder), "the edit revives this folder");
}

#[tokio::test]
async fn what_moves_out_of_a_deleted_folder_or_out_of_the_pair_is_told_apart() {
    // Arrange
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    let stays = a.fx.synced_file("d/stays", SMALL);
    let leaves = a.fx.synced_folder("leaves");
    a.fx.synced_file("leaves/in", LARGE);
    a.is_up_to_date();
    a.fx.server.relocate(stays, ROOT, "stays");
    a.fx.server.remove(folder);
    a.fx.server.relocate(leaves, Uuid::from_u128(99), "leaves");

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["stays"]);
    assert_eq!(a.node_of("stays"), Some(stays));
    assert_eq!(a.fx.fs.trashed(), ["leaves/in", "leaves", "d"]);
    assert!(a.fx.server.node(leaves).is_some(), "only here it is gone");
}

#[tokio::test]
async fn the_tombstone_of_the_pairs_own_folder_deletes_nothing() {
    // Arrange
    let mut a = device();
    a.fx.synced_file("f", SMALL);
    a.is_up_to_date();
    let mut rows = a.fx.server.changes(&mut SeenNodes::new());
    rows[0].node_id = ROOT;
    rows[0].state = sync_core_proto::ChangeState::Tombstone;
    let cursor = Cursor::new(1, 9);
    a.fx.index.take_rows(&rows, cursor).expect("rows");

    // Act
    let applied = a.apply().await;

    // Assert
    assert_eq!(applied, Applied::default());
    a.fx.assert_synced("f");
}

#[tokio::test]
async fn finder_settings_do_not_keep_a_deleted_folder() {
    // Arrange
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    a.fx.synced_folder("d/sub");
    a.fx.synced_file("d/in", SMALL);
    a.is_up_to_date();
    a.fx.fs.add_file("d/.DS_Store", SMALL);
    a.fx.fs.add_file("d/sub/.DS_Store", SMALL);
    a.fx.server.remove(folder);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(
        a.fx.fs.trashed(),
        ["d/in", "d/sub/.DS_Store", "d/sub", "d/.DS_Store", "d"]
    );
    assert!(a.paths().is_empty());
}

#[tokio::test]
async fn finder_settings_stay_in_a_folder_that_something_else_keeps() {
    // Arrange
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    a.fx.synced_file("d/in", SMALL);
    a.is_up_to_date();
    a.fx.fs.add_file("d/.DS_Store", SMALL);
    a.fx.fs.add_file("d/scratch.tmp", SMALL);
    a.fx.server.remove(folder);

    // Act
    a.pull().await;

    // Assert
    assert_eq!(a.fx.fs.trashed(), ["d/in"]);
    assert_eq!(a.fx.fs.read("d/.DS_Store").expect("kept"), SMALL);
}
