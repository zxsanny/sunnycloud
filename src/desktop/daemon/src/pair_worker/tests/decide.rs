use super::{LARGE, SMALL, fixture, set};
use crate::local_index::EntryState;

#[tokio::test]
async fn a_save_in_place_is_one_update_of_the_same_node_however_the_editor_does_it() {
    type Save = fn(&super::FakeFs);
    let editors: [(&str, Save); 3] = [
        ("rename-over", |fs| {
            fs.add_file("doc.tmp", b"edited");
            fs.rename("doc.tmp", "doc");
        }),
        ("delete-and-recreate", |fs| {
            fs.remove("doc");
            fs.add_file("doc", b"edited");
        }),
        ("backup-swap", |fs| {
            fs.rename("doc", "doc~");
            fs.add_file("doc", b"edited");
            fs.remove("doc~");
        }),
    ];
    for (editor, save) in editors {
        // Arrange
        let fx = fixture();
        let node = fx.synced_file("doc", SMALL);

        // Act
        save(&fx.fs);
        let gone = fx.changes(&["doc", "doc.tmp", "doc~"]).await;

        // Assert
        assert!(gone.is_empty(), "{editor}");
        assert_eq!(fx.server.calls(), ["stage doc", "commit 1"], "{editor}");
        assert_eq!(fx.server.names(), ["doc"], "{editor}: no copy");
        assert_eq!(fx.entry("doc").expect("entry").node_id, Some(node));
        fx.assert_synced("doc");
    }
}

#[tokio::test]
async fn the_echo_of_a_download_and_a_touched_file_send_nothing() {
    // Arrange
    let fx = fixture();
    fx.synced_file("doc", SMALL);

    // Act
    fx.changes(&["doc"]).await;
    fx.fs.edit_file("doc", SMALL, 77);
    fx.changes(&["doc"]).await;

    // Assert
    assert!(fx.server.calls().is_empty());
    fx.assert_synced("doc");
    assert_eq!(fx.entry("doc").expect("entry").mtime_ns, 77);
}

#[tokio::test]
async fn other_bytes_with_the_same_size_and_time_are_uploaded_on_the_downloaded_revision() {
    // Arrange
    let fx = fixture();
    let node = fx.synced_file("doc", b"12345");

    // Act
    fx.fs.edit_file("doc", b"54321", 0);
    fx.changes(&["doc"]).await;

    // Assert
    assert_eq!(fx.server.calls(), ["stage doc", "commit 1"]);
    assert_eq!(fx.server.names(), ["doc"], "the base revision was right");
    assert_eq!(fx.entry("doc").expect("entry").node_id, Some(node));
    fx.assert_synced("doc");
}

#[tokio::test]
async fn a_known_file_at_a_new_path_is_one_move() {
    // Arrange
    let fx = fixture();
    fx.synced_folder("a");
    let to = fx.synced_folder("b");
    let node = fx.synced_file("a/x.txt", LARGE);

    // Act
    fx.fs.rename("a/x.txt", "b/x.txt");
    let gone = fx.changes(&["a/x.txt", "b/x.txt"]).await;
    let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
    fx.deletes(&gone).await;

    // Assert
    assert_eq!(fx.server.calls(), ["move x.txt"]);
    assert_eq!(fx.server.node(node).expect("node").parent, to);
    assert_eq!(fx.entry("a/x.txt"), None);
    fx.assert_synced("b/x.txt");
}

#[tokio::test]
async fn a_new_file_with_the_reused_id_of_a_deleted_one_does_not_take_its_node() {
    // Arrange
    let fx = fixture();
    let shared = fx.synced_file("shared", SMALL);

    // Act
    fx.fs.rename("shared", "private");
    fx.fs.edit_file("private", b"secret", 5);
    let gone = fx.changes(&["private", "shared"]).await;

    // Assert
    assert_eq!(fx.server.calls(), ["stage private", "commit 1"]);
    assert_ne!(fx.entry("private").expect("entry").node_id, Some(shared));
    assert_eq!(gone, set(&["shared"]));
    fx.assert_synced("private");
}

#[tokio::test]
async fn a_new_file_gets_its_folders_first_and_a_folder_that_exists_on_the_server_is_used() {
    // Arrange
    let fx = fixture();
    let there = fx.server.add_folder(super::ROOT, "a");
    fx.fs.add_dir("a");
    fx.fs.add_dir("a/b");
    fx.fs.add_file("a/b/x", SMALL);

    // Act: only the file settled
    fx.changes(&["a/b/x"]).await;

    // Assert
    assert_eq!(
        fx.server.calls(),
        ["create_folder a", "create_folder b", "stage x", "commit 1"]
    );
    assert_eq!(fx.entry("a").expect("entry").node_id, Some(there));
    assert_eq!(fx.entry("a/b").expect("entry").state, EntryState::Synced);
    fx.assert_synced("a/b/x");
}

#[tokio::test]
async fn a_folder_in_the_place_of_a_file_waits_for_the_delete_of_the_file() {
    // Arrange
    let fx = fixture();
    let file = fx.synced_file("x", SMALL);
    fx.fs.remove("x");
    fx.fs.add_dir("x");
    fx.fs.add_file("x/inside", SMALL);

    // Act
    let gone = fx.changes(&["x", "x/inside"]).await;
    fx.deletes(&["x"]).await;
    fx.changes(&["x", "x/inside"]).await;

    // Assert
    assert_eq!(gone, set(&["x"]));
    assert_eq!(fx.server.node(file), None);
    assert_eq!(
        fx.server.calls(),
        [
            "delete x with base",
            "create_folder x",
            "stage inside",
            "commit 1"
        ]
    );
    fx.assert_synced("x/inside");
}

#[tokio::test]
async fn a_file_that_cannot_be_read_now_changes_nothing() {
    // Arrange
    let fx = fixture();
    fx.synced_file("locked", SMALL);
    fx.fs.edit_file("locked", b"edited", 9);
    fx.fs.lock_file("locked");
    let before = fx.entry("locked");

    // Act
    let gone = fx.changes(&["locked"]).await;

    // Assert
    assert!(gone.is_empty());
    assert!(fx.server.calls().is_empty());
    assert_eq!(fx.entry("locked"), before);
}

#[tokio::test]
async fn a_hard_link_is_a_file_of_its_own() {
    // Arrange
    let fx = fixture();
    let node = fx.synced_file("a", SMALL);
    fx.fs.hard_link("a", "b");

    // Act
    fx.changes(&["b"]).await;

    // Assert
    fx.assert_synced("a");
    fx.assert_synced("b");
    assert_eq!(fx.entry("a").expect("entry").node_id, Some(node));
    assert_ne!(fx.entry("b").expect("entry").node_id, Some(node));
}
