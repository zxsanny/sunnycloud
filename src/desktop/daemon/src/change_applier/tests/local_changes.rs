//! Nothing the user has not sent yet is ever replaced, moved or deleted (AC-8).

use sync_core::SyncError;

use super::*;
use crate::local_index::Problem;

#[tokio::test]
async fn files_with_a_change_of_their_own_keep_their_rows_until_it_is_sent() {
    // Arrange
    let mut a = device();
    let nodes = ["dirty", "conflict", "held", "edited"].map(|p| a.fx.synced_file(p, SMALL));
    let deleted = a.fx.synced_file("deleted", SMALL);
    a.is_up_to_date();
    a.set_state("dirty", EntryState::Dirty);
    a.set_state("conflict", EntryState::Conflict);
    a.set_state("held", EntryState::DeleteHeld);
    // Not settled yet: only the disk knows.
    a.fx.fs.edit_file("edited", b"mine", 7);
    a.set_state("deleted", EntryState::Dirty);
    for node in nodes {
        a.fx.server.edit(node, LARGE);
    }
    a.fx.server.remove(deleted);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 5);
    for path in ["dirty", "conflict", "held", "deleted"] {
        assert_eq!(a.fx.fs.read(path).expect("file"), SMALL, "{path}");
    }
    assert_eq!(a.fx.fs.read("edited").expect("file"), b"mine");
    assert!(a.fx.fs.trashed().is_empty());

    // Act: the edit is sent with the revision it is based on, then the feed goes on.
    a.fx.changes(&["edited"]).await;
    let sent = a.fx.server.calls();
    let while_unread = a.apply().await;
    let mine = a.fx.fs.read("edited").expect("file");
    let left = a.pull().await;

    // Assert
    assert_eq!(sent, ["stage edited", "commit 1"]);
    assert!(
        while_unread.poll_again,
        "the row may be older than the edit"
    );
    assert_eq!(mine, b"mine");
    assert_eq!(left, 4);
    assert_eq!(a.fx.fs.read("edited").expect("file"), b"mine");
    assert_eq!(
        a.fx.fs.read("edited (conflict)").expect("the other edit"),
        LARGE
    );
}

#[tokio::test]
async fn a_row_that_waits_holds_nothing_else_back_and_survives_a_restart() {
    // Arrange
    let mut a = device();
    let refused = a.fx.synced_file("refused", SMALL);
    a.is_up_to_date();
    a.fx.fs.edit_file("refused", LARGE, 7);
    a.fx.server.refuse(Some(SyncError::QuotaExceeded));
    a.fx.changes(&["refused"]).await;
    a.fx.server.edit(refused, b"theirs");
    a.fx.server.add_file(ROOT, "other", SMALL);

    // Act
    let waiting = a.pull().await;
    let cursor = a.fx.index.cursor().expect("cursor").expect("stored");
    a.restart().await;
    let after_restart = a.apply().await.waiting;

    // Assert
    assert_eq!((waiting, after_restart), (1, 1));
    assert!(cursor.seq >= 2, "{cursor:?}");
    a.fx.assert_synced("other");
    assert_eq!(a.fx.fs.read("refused").expect("file"), LARGE);
    let entry = a.fx.entry("refused").expect("entry");
    assert_eq!(entry.problem, Some(Problem::QuotaExceeded));

    // Act: there is space again.
    a.fx.server.refuse(None);
    a.fx.changes(&["refused"]).await;
    let left = a.pull().await;

    // Assert
    assert_eq!(left, 0);
    assert_eq!(a.fx.fs.read("refused").expect("file"), LARGE);
    a.fx.assert_synced("refused");
    let copy = a.fx.fs.read("refused (conflict)").expect("the other edit");
    assert_eq!(copy, b"theirs");
}

#[tokio::test]
async fn an_edit_during_the_download_is_not_replaced() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("f", SMALL);
    a.is_up_to_date();
    a.fx.server.edit(node, LARGE);
    a.fx.server.add_file(ROOT, "new", LARGE);
    let fs = a.fx.fs.clone();
    a.fx.server.during_download(move || {
        fs.edit_file("f", b"mine", 7);
        fs.add_file("new", b"mine too");
    });

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 2);
    assert_eq!(a.paths(), ["f", "new"], "no temp file is left");
    assert_eq!(a.fx.fs.read("f").expect("file"), b"mine");
    assert_eq!(a.fx.fs.read("new").expect("file"), b"mine too");
}

#[tokio::test]
async fn a_new_file_whose_answer_was_lost_does_not_come_back_as_a_second_one() {
    // Arrange: the name is taken on the server, so the file becomes a conflict copy there.
    let mut a = device();
    a.fx.server.add_file(ROOT, "f", b"theirs");
    a.fx.fs.add_file("f", SMALL);
    a.fx.server.lose_answers(1);
    a.fx.try_changes(&["f"]).await.expect_err("no answer");

    // Act
    let waiting = a.pull().await;
    let before = a.paths();
    a.fx.changes(&[]).await;
    let left = a.pull().await;

    // Assert
    assert_eq!(waiting, 2);
    assert_eq!(before, ["f"]);
    assert_eq!(left, 0);
    assert_eq!(a.paths(), ["f", "f (conflict)"]);
    assert_eq!(a.fx.fs.read("f").expect("file"), b"theirs");
    assert_eq!(a.fx.fs.read("f (conflict)").expect("file"), SMALL);
}

#[tokio::test]
async fn a_local_rename_and_a_local_delete_are_not_undone_by_older_rows() {
    // Arrange
    let mut a = device();
    let renamed = a.fx.synced_file("old name", SMALL);
    let deleted = a.fx.synced_file("deleted", SMALL);
    a.is_up_to_date();
    a.fx.server.edit(renamed, b"theirs");
    a.fx.server.edit(deleted, b"theirs");
    a.poll();

    // Act: both are sent after the feed was read.
    a.fx.fs.rename("old name", "new name");
    a.fx.changes(&["old name", "new name"]).await;
    a.fx.fs.remove("deleted");
    a.fx.deletes(&["deleted"]).await;
    let while_unread = a.apply().await;
    let names = a.paths();
    let left = a.pull().await;

    // Assert
    assert!(while_unread.poll_again);
    assert!(!names.contains(&"old name".to_owned()), "{names:?}");
    assert_eq!(left, 0);
    assert_eq!(a.paths(), ["deleted", "new name"]);
    assert_eq!(a.fx.fs.read("new name").expect("file"), b"theirs");
    let back = a.fx.fs.read("deleted").expect("an edit beats a delete");
    assert_eq!(back, b"theirs");
}

#[tokio::test]
async fn an_edit_inside_a_folder_moved_elsewhere_lands_on_the_same_file() {
    // Arrange
    let mut a = device();
    let d = a.fx.synced_folder("d");
    let file = a.fx.synced_file("d/f.txt", SMALL);
    let mut b = second_device(&a);
    b.pull().await;
    a.is_up_to_date();
    b.is_up_to_date();

    // Act: A moves the folder while B, offline, edits the file in it.
    let x = a.fx.server.add_folder(ROOT, "x");
    a.fx.server.relocate(d, x, "d");
    b.fx.fs.edit_file("d/f.txt", LARGE, 7);
    let waiting = b.pull().await;
    let in_place = b.paths();
    b.fx.changes(&["d/f.txt"]).await;
    let left = b.pull().await;
    a.pull().await;

    // Assert
    assert_eq!(waiting, 1);
    assert_eq!(in_place, ["d", "d/f.txt", "x"]);
    assert_eq!(left, 0);
    for device in [&a, &b] {
        assert_eq!(device.paths(), ["x", "x/d", "x/d/f.txt"]);
        assert_eq!(device.node_of("x/d/f.txt"), Some(file));
        assert_eq!(device.fx.fs.read("x/d/f.txt").expect("file"), LARGE);
    }
    assert_eq!(a.fx.server.names(), ["d", "f.txt", "x"], "no conflict copy");
}

#[tokio::test]
async fn a_name_taken_by_a_local_file_waits_for_it() {
    // Arrange
    let mut a = device();
    a.fx.fs.add_file("f", b"mine");
    a.fx.fs.add_dir("folder");
    let folder = a.fx.server.add_folder(ROOT, "folder");
    a.fx.server.add_file(folder, "in", SMALL);
    a.fx.server.add_file(ROOT, "f", b"theirs");

    // Act
    let waiting = a.pull().await;
    let mine = a.fx.fs.read("f").expect("file");
    a.fx.changes(&["f"]).await;
    let left = a.pull().await;

    // Assert
    assert_eq!((waiting, left), (1, 0));
    assert_eq!(
        a.node_of("folder"),
        Some(folder),
        "the folder is the same one"
    );
    a.fx.assert_synced("folder/in");
    assert_eq!(mine, b"mine");
    assert_eq!(a.fx.fs.read("f").expect("file"), b"theirs");
    assert_eq!(a.fx.fs.read("f (conflict)").expect("file"), b"mine");
}

#[tokio::test]
async fn a_file_has_its_original_date_on_the_other_computer() {
    // Arrange
    let written = 1_793_956_272_123_456_000;
    let a = device();
    a.fx.fs.add_file("small", b"");
    a.fx.fs.add_file("large", b"");
    a.fx.fs.edit_file("small", SMALL, written);
    a.fx.fs.edit_file("large", LARGE, written + 789);
    a.fx.changes(&["small", "large"]).await;
    let mut b = second_device(&a);

    // Act
    let waiting = b.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    for path in ["small", "large"] {
        let entry = b.fx.entry(path).expect("entry");
        assert_eq!(entry.mtime_ns, written, "{path}: whole microseconds");
    }
    b.assert_no_echo().await;
}
