use std::collections::BTreeSet;

use super::{Fixture, LARGE, SMALL, fixture, fixture_on, set};
use crate::local_index::{EntryState, PairState};

const FILES: usize = 2000;

impl Fixture {
    /// The folder `d` with this many files, in sync.
    fn big_folder(&self, files: usize) -> uuid::Uuid {
        let node = self.synced_folder("d");
        for n in 0..files {
            self.synced_file(&format!("d/{n}"), format!("file {n}").as_bytes());
        }
        node
    }

    fn paths_below(&self, folder: &str) -> Vec<String> {
        let below = self.index.entries_under(self.pair_id, folder);
        let paths = below.expect("entries").into_iter().map(|e| e.rel_path);
        paths.collect()
    }

    /// What a rescan reports after `d` became `e`: the old paths and the new ones.
    async fn renamed_d_to_e(&self, files: usize) -> BTreeSet<String> {
        let mut paths = vec!["d".to_owned(), "e".to_owned()];
        paths.extend((0..files).flat_map(|n| [format!("d/{n}"), format!("e/{n}")]));
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        self.changes(&paths).await
    }
}

#[tokio::test]
async fn a_renamed_folder_is_one_move_and_nothing_in_it_is_sent_or_deleted() {
    // Arrange
    let fx = fixture();
    let node = fx.big_folder(FILES);

    // Act
    fx.fs.rename("d", "e");
    let gone = fx.renamed_d_to_e(FILES).await;
    let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
    fx.deletes(&gone).await;

    // Assert
    assert_eq!(fx.server.calls(), ["move e"]);
    assert_eq!(fx.entry("e").expect("entry").node_id, Some(node));
    assert!(fx.paths_below("d").is_empty() && fx.entry("d").is_none());
    assert_eq!(fx.paths_below("e").len(), FILES);
    fx.assert_synced("e/7");
}

#[tokio::test]
async fn a_folder_without_a_stable_id_is_moved_when_both_hold_the_same_files() {
    // Arrange: the files of the second pair differ only in the bytes
    let fx = fixture();
    let node = fx.big_folder(FILES);
    fx.synced_folder("other");
    fx.synced_file("other/1", b"file X");

    // Act
    fx.fs.rename("d", "e");
    fx.fs.forget_ids("e");
    fx.fs.remove("other/1");
    fx.fs.remove("other");
    // The watcher may report the old folder a moment before the new one.
    let gone = fx.changes(&["d", "other"]).await;
    let report = fx.pass().send_changes(&set(&["e"]), &gone).await;

    // Assert
    assert!(report.expect("changes").gone.is_empty());
    assert_eq!(gone, set(&["d", "other"]));
    assert_eq!(fx.server.calls(), ["move e"]);
    assert_eq!(fx.entry("e").expect("entry").node_id, Some(node));
    assert_eq!(fx.paths_below("e").len(), FILES);
}

#[tokio::test]
async fn a_folder_without_a_stable_id_whose_content_changed_is_new_and_its_deletes_are_held() {
    // Arrange
    let fx = fixture();
    let node = fx.big_folder(FILES);

    // Act: the same size and time, other bytes
    fx.fs.rename("d", "e");
    fx.fs.forget_ids("e");
    fx.fs.edit_file("e/7", b"file X", 0);
    let gone = fx.renamed_d_to_e(FILES).await;
    fx.server.calls();
    let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
    fx.deletes(&gone).await;

    // Assert
    assert_eq!(fx.server.calls(), [""; 0], "nothing is deleted");
    let pair = fx.index.get_pair(fx.pair_id).expect("pair").expect("pair");
    assert_eq!(pair.state, PairState::HoldMassDelete);
    let detail = pair.hold_detail.expect("detail");
    assert!(detail.contains("\"local_deletes\":2000"), "{detail:.200}");
    assert!(fx.server.node(node).is_some());
    assert_ne!(fx.entry("e").expect("entry").node_id, Some(node));
    fx.assert_synced("e/7");
}

#[tokio::test]
async fn a_new_folder_with_the_reused_id_of_a_deleted_one_does_not_take_its_node() {
    for (was_empty, what) in [(false, "with a file"), (true, "empty")] {
        // Arrange
        let fx = fixture();
        let shared = fx.synced_folder("shared");
        if was_empty {
            // It was empty when it was synced and has had files since, which changed its time.
            let mut entry = fx.entry("shared").expect("entry");
            entry.mtime_ns = 5;
            fx.index.upsert_entries(&[entry]).expect("store");
        } else {
            fx.synced_file("shared/x", SMALL);
            fx.fs.remove("shared/x");
        }

        // Act
        fx.fs.rename("shared", "private");
        fx.fs.add_file("private/x", b"other");
        fx.changes(&["private", "private/x", "shared"]).await;

        // Assert
        let calls = ["create_folder private", "stage x", "commit 1"];
        assert_eq!(fx.server.calls(), calls, "{what}");
        let private = fx.entry("private").expect("entry").node_id;
        assert_ne!(private, Some(shared), "{what}");
        fx.assert_synced("private/x");
    }
}

#[tokio::test]
async fn a_new_folder_that_got_every_file_of_a_removed_one_is_still_a_new_folder() {
    // Arrange
    let fx = fixture();
    let shared = fx.synced_folder("shared");
    let file = fx.synced_file("shared/x", SMALL);

    // Act
    fx.fs.add_dir("private");
    fx.fs.rename("shared/x", "private/x");
    fx.fs.remove("shared");
    fx.changes(&["private", "private/x", "shared", "shared/x"])
        .await;

    // Assert
    assert_eq!(fx.server.calls(), ["create_folder private", "move x"]);
    let private = fx.entry("private").expect("entry").node_id.expect("node");
    assert_ne!(private, shared);
    assert_eq!(fx.server.node(file).expect("node").parent, private);
}

#[tokio::test]
async fn an_empty_folder_and_folders_renamed_inside_a_renamed_one_keep_their_nodes() {
    // Arrange
    let fx = fixture();
    let empty = fx.synced_folder("empty");
    let outer = fx.synced_folder("z");
    let inner = fx.synced_folder("z/in");
    let file = fx.synced_file("z/in/x", LARGE);
    fx.synced_file("z/y", SMALL);

    // Act: the new names sort before the old ones, and only the innermost file has settled
    fx.fs.rename("empty", "bare");
    fx.fs.rename("z/in", "z/a");
    fx.fs.rename("z", "c");
    fx.changes(&["bare", "c/a/x"]).await;

    // Assert
    assert_eq!(fx.server.calls(), ["move bare", "move c", "move a"]);
    for (path, node) in [("bare", empty), ("c", outer), ("c/a", inner)] {
        assert_eq!(fx.entry(path).expect(path).node_id, Some(node), "{path}");
    }
    assert_eq!(fx.entry("c/a/x").expect("entry").node_id, Some(file));
    fx.assert_synced("c/a/x");
}

#[tokio::test]
async fn a_folder_the_server_does_not_move_is_created_and_its_files_are_moved_into_it() {
    // Arrange: another device made a folder of the new name
    let fx = fixture();
    let old = fx.synced_folder("d");
    let file = fx.synced_file("d/x", LARGE);
    let there = fx.server.add_folder(super::ROOT, "e");

    // Act
    fx.fs.rename("d", "e");
    let gone = fx.changes(&["d", "d/x", "e", "e/x"]).await;
    let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
    fx.deletes(&gone).await;

    // Assert
    let calls = [
        "move e",
        "create_folder e",
        "move x",
        "delete d without base",
    ];
    assert_eq!(fx.server.calls(), calls);
    assert_eq!(fx.entry("e").expect("entry").node_id, Some(there));
    assert_eq!(fx.server.node(file).expect("node").parent, there);
    assert_eq!(fx.server.node(old), None);
    fx.assert_synced("e/x");
}

#[tokio::test]
async fn a_case_only_rename_on_a_case_insensitive_root_is_one_move_of_the_same_node() {
    // Both spellings find the file, so the old one settles as well, and in either order.
    let orders: [&[&str]; 3] = [
        &["Report.txt", "report.txt"],
        &["Report.txt"],
        &["report.txt"],
    ];
    for settled in orders {
        // Arrange
        let fx = fixture_on(true);
        let node = fx.synced_file("Report.txt", SMALL);

        // Act
        fx.fs.rename("Report.txt", "report.txt");
        fx.fs.edit_file("report.txt", b"edited", 9);
        let gone = fx.changes(settled).await;

        // Assert
        assert!(gone.is_empty(), "{settled:?}");
        let calls = ["move report.txt", "stage report.txt", "commit 1"];
        assert_eq!(fx.server.calls(), calls, "{settled:?}");
        assert_eq!(fx.server.node(node).expect("node").name, "report.txt");
        let entries = fx.index.entries(fx.pair_id).expect("entries");
        let paths: Vec<&str> = entries.iter().map(|e| e.rel_path.as_str()).collect();
        assert_eq!(paths, ["report.txt"], "{settled:?}");
        fx.assert_synced("report.txt");
    }
}

#[tokio::test]
async fn a_case_only_rename_of_a_folder_brings_what_is_in_it_along() {
    // Arrange
    let fx = fixture_on(true);
    let node = fx.synced_folder("Docs");
    let file = fx.synced_file("Docs/x", LARGE);

    // Act
    fx.fs.rename("Docs", "docs");
    let gone = fx.changes(&["Docs", "Docs/x", "docs", "docs/x"]).await;

    // Assert
    assert!(gone.is_empty());
    assert_eq!(fx.server.calls(), ["move docs"]);
    assert_eq!(fx.entry("docs").expect("entry").node_id, Some(node));
    assert_eq!(fx.paths_below("docs"), ["docs/x"]);
    assert_eq!(fx.entry("docs/x").expect("entry").node_id, Some(file));
    fx.assert_synced("docs/x");
}

#[tokio::test]
async fn files_whose_names_differ_only_in_case_are_both_sent_and_both_kept() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("A.txt", b"upper");
    fx.fs.add_file("a.txt", b"lower");

    // Act: the second round edits the one that became the copy
    fx.changes(&["A.txt", "a.txt"]).await;
    let first = fx.server.names();
    fx.fs.edit_file("a.txt", b"edited", 9);
    fx.changes(&["a.txt"]).await;

    // Assert
    assert_eq!(first, ["A.txt", "a.txt (conflict)"]);
    assert_eq!(fx.fs.read("A.txt").expect("file"), b"upper");
    assert_eq!(fx.fs.read("a.txt").expect("file"), b"edited");
    fx.assert_synced("A.txt");
    fx.assert_synced("a.txt");
}

#[tokio::test]
async fn folders_whose_names_differ_only_in_case_share_a_node_that_outlives_one_of_them() {
    // Arrange
    let fx = fixture();
    let node = fx.synced_folder("D");
    fx.fs.add_dir("d");
    fx.changes(&["d"]).await;
    let shared = fx.entry("d").expect("entry").node_id;

    // Act: one is renamed, then another one of the same name is removed
    fx.fs.rename("d", "e");
    let gone = fx.changes(&["d", "e"]).await;
    let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
    fx.deletes(&gone).await;

    // Assert
    assert_eq!(shared, Some(node));
    assert_eq!(
        fx.server.calls(),
        ["create_folder d", "create_folder e"],
        "the node of D is neither renamed nor deleted"
    );
    assert_eq!(fx.server.node(node).expect("node").name, "D");
    assert_eq!(fx.entry("D").expect("entry").state, EntryState::Synced);
    assert_eq!(fx.entry("d"), None);
}

#[tokio::test]
async fn a_name_the_index_cannot_hold_does_not_stop_the_other_files() {
    // Arrange: NTFS allows 255 characters, the server 255 bytes
    let fx = fixture_on(true);
    let long = "ї".repeat(200);
    fx.fs.add_file(&long, SMALL);
    fx.fs.add_file("x", SMALL);

    // Act
    let gone = fx.changes(&["x", &long]).await;

    // Assert
    assert!(gone.is_empty());
    assert_eq!(fx.server.calls(), ["stage x", "commit 1"]);
    fx.assert_synced("x");
}
