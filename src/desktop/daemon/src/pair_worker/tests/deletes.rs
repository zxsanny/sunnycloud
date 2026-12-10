use super::{SMALL, fixture, set};
use crate::delete_guard::{Resolution, SENTINEL_NAME};
use crate::local_index::EntryState;
use crate::platform_fs::EntryKind;
use ipc_schema::HoldDecision;

#[tokio::test]
async fn a_removed_folder_goes_file_by_file_with_base_revisions_and_then_itself() {
    // Arrange
    let fx = fixture();
    fx.synced_folder("d");
    for n in 0..198 {
        fx.synced_file(&format!("d/{n}"), SMALL);
        fx.fs.remove(&format!("d/{n}"));
    }
    fx.fs.remove("d");

    // Act
    fx.deletes(&["d"]).await;

    // Assert
    let calls = fx.server.calls();
    let (last, files) = calls.split_last().expect("calls");
    assert_eq!(files.len(), 198);
    assert!(files.iter().all(|call| call.ends_with("with base")));
    assert_eq!(last, "delete d without base");
    assert!(fx.server.names().is_empty());
    assert!(fx.index.entries(fx.pair_id).expect("entries").is_empty());
}

#[tokio::test]
async fn a_mass_delete_is_held_and_sent_only_after_the_confirmation() {
    // Arrange
    let fx = fixture();
    let names: Vec<String> = (0..200).map(|n| format!("f{n}")).collect();
    let paths: Vec<&str> = names.iter().map(String::as_str).collect();
    for path in &paths {
        fx.synced_file(path, SMALL);
        fx.fs.remove(path);
    }

    // Act
    fx.deletes(&paths).await;
    let held = fx.server.calls();
    let state = fx.entry("f0").expect("entry").state;
    let resolved = fx.guard.resolve(fx.pair_id, HoldDecision::ConfirmDeletes);
    let Ok(Resolution::Release(released)) = resolved else {
        panic!("released")
    };
    // One of them is back meanwhile.
    fx.fs.add_file("f7", SMALL);
    let confirmed = released.local.into_iter().collect();
    fx.pass()
        .send_deletes(&confirmed, true)
        .await
        .expect("deletes");

    // Assert
    assert!(held.is_empty());
    assert_eq!(state, EntryState::DeleteHeld);
    let calls = fx.server.calls();
    assert_eq!(calls.len(), 199);
    assert!(calls.iter().all(|call| call.ends_with("with base")));
    assert_eq!(fx.server.names(), ["f7"]);
}

#[tokio::test]
async fn an_edit_on_another_device_beats_the_delete_and_keeps_its_folder() {
    // Arrange
    let fx = fixture();
    let folder = fx.synced_folder("d");
    let edited = fx.synced_file("d/edited", SMALL);
    fx.synced_file("d/other", SMALL);
    fx.server.edit(edited, b"elsewhere");
    for path in ["d/edited", "d/other", "d"] {
        fx.fs.remove(path);
    }

    // Act
    fx.deletes(&["d"]).await;

    // Assert
    assert!(fx.server.node(edited).is_some());
    assert!(fx.server.node(folder).is_some());
    assert_eq!(fx.server.names(), ["d", "edited"]);
    assert_eq!(fx.entry("d/edited"), None, "the feed brings it back");
    assert_eq!(fx.entry("d").expect("entry").node_id, Some(folder));
    assert!(fx.fs.paths().contains(&"d".to_owned()), "into its folder");
}

#[tokio::test]
async fn a_file_that_is_only_in_a_cloud_is_neither_read_nor_deleted() {
    // Arrange
    let fx = fixture();
    let node = fx.synced_file("doc", SMALL);
    fx.fs.set_kind("doc", EntryKind::Placeholder);
    fx.fs.add_file("new", SMALL);
    fx.fs.set_kind("new", EntryKind::Placeholder);

    // Act
    fx.changes(&["doc", "new"]).await;
    let marked = fx.entry("doc").expect("entry");
    fx.fs.remove("doc");
    fx.deletes(&["doc"]).await;

    // Assert
    assert_eq!(marked.state, EntryState::SkippedPlaceholder);
    assert!(fx.server.node(node).is_some());
    assert_eq!(fx.server.calls(), Vec::<String>::new());
    let opened = fx.fs.opened();
    let read: Vec<_> = opened.iter().filter(|p| *p != SENTINEL_NAME).collect();
    assert!(read.is_empty(), "{read:?}");

    // Act: its content is back.
    fx.fs.add_file("doc", SMALL);
    fx.changes(&["doc"]).await;

    // Assert
    fx.assert_synced("doc");
    assert_eq!(fx.entry("doc").expect("entry").node_id, Some(node));
}

#[tokio::test]
async fn nothing_is_deleted_when_the_root_is_not_the_pairs_root() {
    // Arrange: an unmounted disk leaves an empty folder
    let fx = fixture();
    let node = fx.synced_file("doc", SMALL);
    fx.fs.remove("doc");
    fx.fs.remove(SENTINEL_NAME);

    // Act: the guard's own way, and deletes the user confirmed before
    let pass = fx.pass();
    for confirmed in [false, true] {
        let sent = pass.send_deletes(&set(&["doc"]), confirmed).await;
        sent.expect("deletes");
    }

    // Assert
    assert!(fx.server.node(node).is_some());
    let state = fx.entry("doc").expect("entry").state;
    assert_eq!(state, EntryState::Synced);
}

#[tokio::test]
async fn a_file_with_an_unknown_revision_is_not_deleted_on_the_server() {
    // Arrange
    let fx = fixture();
    let node = fx.synced_file("doc", SMALL);
    let mut entry = fx.entry("doc").expect("entry");
    entry.revision_id = None;
    fx.index.upsert_entries(&[entry]).expect("store");
    fx.fs.remove("doc");

    // Act
    fx.deletes(&["doc"]).await;

    // Assert
    assert!(fx.server.node(node).is_some());
    assert_eq!(fx.entry("doc"), None);
}

#[tokio::test]
async fn a_name_the_server_does_not_accept_deletes_nothing_there() {
    // Arrange
    let fx = fixture();
    fx.synced_folder("d");
    fx.synced_file("d/in", SMALL);
    fx.synced_file("f", SMALL);
    fx.synced_file("gone", SMALL);
    let node = fx.entry("f").expect("entry").node_id;
    fx.fs.rename("d", "d\n");
    fx.fs.rename("f", "f\u{202E}");
    fx.fs.edit_file("f\u{202E}", b"edited", 5);
    fx.fs.remove("gone");

    // Act
    fx.deletes(&["d", "d/in", "f", "gone"]).await;
    let kept = fx.server.names();
    fx.fs.remove("f\u{202E}");
    fx.deletes(&["f"]).await;
    fx.fs.rename("d\n", "e");
    fx.changes(&["d", "e", "e/in"]).await;

    // Assert
    assert_eq!(kept, ["d", "f", "in"]);
    assert!(fx.server.node(node.expect("node")).is_none());
    assert_eq!(fx.server.names(), ["e", "in"]);
    fx.assert_synced("e/in");
}
