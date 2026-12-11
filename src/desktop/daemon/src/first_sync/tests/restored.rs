//! The server was restored from a backup (AC-4, AC-6, NFT-RES-07): nothing is deleted and nothing is lost.

use super::*;

#[tokio::test]
async fn what_the_backup_does_not_have_is_sent_again_and_what_it_has_comes_back() {
    // Arrange
    let mut a = device();
    a.fx.synced_file("same", SMALL);
    let deleted = a.fx.synced_file("deleted later", SMALL);
    let backup = a.fx.server.backup();
    a.fx.synced_folder("new");
    a.fx.synced_file("new/a", LARGE);
    a.is_up_to_date();
    a.fx.server.remove(deleted);
    a.pull().await;
    a.fx.fs.add_file("made offline", SMALL);
    a.fx.server.restore(backup);
    a.owes(MergeKind::KeepAll);
    let trashed = a.fx.fs.trashed().len();

    // Act
    a.settle().await;

    // Assert
    let expected = ["deleted later", "made offline", "new", "new/a", "same"];
    assert_eq!(a.paths(), expected);
    let mut names = a.fx.server.names();
    names.retain(|name| name != "unrelated");
    assert_eq!(names, ["a", "deleted later", "made offline", "new", "same"]);
    assert_eq!(a.fx.fs.trashed().len(), trashed);
    let calls = a.fx.server.calls();
    assert!(calls.iter().all(|call| !call.starts_with("delete")));
    assert!(!calls.contains(&"stage same".to_owned()), "{calls:?}");
    a.assert_no_echo().await;
}

#[tokio::test]
async fn a_version_the_backup_does_not_know_is_kept_next_to_the_one_it_has() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("a", b"old");
    let backup = a.fx.server.backup();
    a.is_up_to_date();
    a.fx.server.edit(node, b"newer");
    a.pull().await;
    a.fx.server.restore(backup);
    a.owes(MergeKind::KeepAll);

    // Act
    a.settle().await;

    // Assert
    let both = files(&[("a", b"old"), ("a (conflict)", b"newer")]);
    assert_eq!(a.contents(), both);
    assert!(a.fx.fs.trashed().is_empty());
}

#[tokio::test]
async fn a_newer_version_of_a_file_the_server_knows_is_an_ordinary_update() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("a", b"old");
    a.fx.server.edit(node, b"newer");
    a.owes(MergeKind::KeepAll);

    // Act
    a.settle().await;

    // Assert
    assert_eq!(a.contents(), files(&[("a", b"newer")]));
}

#[tokio::test]
async fn a_file_deleted_here_while_the_index_could_not_tell_comes_back() {
    // Arrange
    let mut a = device();
    a.fx.synced_file("a", SMALL);
    a.fx.fs.remove("a");
    a.owes(MergeKind::KeepAll);

    // Act
    a.settle().await;

    // Assert
    assert_eq!(a.contents(), files(&[("a", SMALL)]));
    assert_eq!(a.fx.server.names().len(), 1);
}

#[tokio::test]
async fn a_folder_the_server_lost_gets_the_name_it_had_there() {
    // Arrange: a disk with the rules of Windows.
    let mut a = with(fixture_on(true));
    let backup = a.fx.server.backup();
    let folder = a.fx.server.add_folder(ROOT, "what?");
    a.fx.server.add_file(folder, "a:b", SMALL);
    a.pull().await;
    a.fx.server.restore(backup);
    a.owes(MergeKind::KeepAll);

    // Act
    a.settle().await;

    // Assert
    assert_eq!(a.paths(), ["what%3F", "what%3F/a%3Ab"]);
    assert_eq!(a.fx.server.names(), ["a:b", "what?"]);
}
