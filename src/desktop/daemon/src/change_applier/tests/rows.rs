use std::sync::{Arc, Mutex};

use super::*;
use crate::local_index::Entry;
use crate::platform_fs::PlatformFs;

#[tokio::test]
async fn new_files_and_folders_come_and_nothing_is_sent_back() {
    // Arrange
    let mut a = device();
    let docs = a.fx.server.add_folder(ROOT, "docs");
    let year = a.fx.server.add_folder(docs, "2026");
    a.fx.server.add_file(year, "large", LARGE);
    a.fx.server.add_file(docs, "empty", b"");
    let (node, revision) = a.fx.server.add_file(ROOT, "small", SMALL);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    let expected = [
        "docs",
        "docs/2026",
        "docs/2026/large",
        "docs/empty",
        "small",
    ];
    assert_eq!(a.paths(), expected);
    a.fx.assert_synced("small");
    a.fx.assert_synced("docs/empty");
    a.fx.assert_synced("docs/2026/large");
    let small = a.fx.entry("small").expect("entry");
    assert_eq!(
        (small.node_id, small.revision_id),
        (Some(node), Some(revision))
    );
    assert_eq!(a.node_of("docs/2026"), Some(year));
    a.assert_no_echo().await;
}

#[tokio::test]
async fn a_folder_that_moves_into_the_pair_brings_what_is_in_it() {
    // Arrange
    let mut a = device();
    let outside = Uuid::from_u128(99);
    let folder = a.fx.server.add_folder(outside, "d");
    let inner = a.fx.server.add_folder(folder, "e");
    a.fx.server.add_file(inner, "f", SMALL);
    let before = a.pull().await;
    let nothing = a.paths();

    // Act
    a.fx.server.relocate(folder, ROOT, "d");
    let waiting = a.pull().await;

    // Assert
    assert_eq!((before, waiting), (0, 0));
    assert!(nothing.is_empty(), "{nothing:?}");
    assert_eq!(a.paths(), ["d", "d/e", "d/e/f"]);
    a.fx.assert_synced("d/e/f");
}

#[tokio::test]
async fn the_entry_is_written_before_the_file_gets_its_name() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("f", SMALL);
    a.is_up_to_date();
    a.fx.server.edit(node, LARGE);
    let (index, pair_id) = (Arc::clone(&a.fx.index), a.fx.pair_id);
    let at_rename: Arc<Mutex<Option<Entry>>> = Arc::default();
    let seen = Arc::clone(&at_rename);
    a.fx.fs.before_rename(Some(Arc::new(move |path| {
        *seen.lock().expect("seen") = index.get_entry(pair_id, path).expect("entry");
    })));

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    let entry = at_rename.lock().expect("seen").clone().expect("a rename");
    let root = a.fx.fs.open_root("/pair".as_ref()).expect("root");
    let stat = a.fx.fs.stat_no_follow(&root, "f").expect("file");
    assert_eq!(entry.state, EntryState::Synced);
    assert_eq!(
        (entry.file_id, entry.size, entry.mtime_ns),
        (stat.id, stat.size, stat.mtime_ns)
    );
    assert_eq!(a.fx.fs.read("f").expect("file"), LARGE);
    a.fx.assert_synced("f");
    a.assert_no_echo().await;
}

#[tokio::test]
async fn equal_content_in_another_revision_is_not_downloaded() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("f", LARGE);
    a.is_up_to_date();
    a.fx.server.edit(node, LARGE);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.fx.server.calls(), Vec::<String>::new());
    a.fx.assert_synced("f");
}

#[tokio::test]
async fn files_that_exchanged_their_names_do_so_here() {
    // Arrange
    let mut a = device();
    let contents: [&[u8]; 3] = [b"one", b"two", b"three"];
    let [one, two, three] =
        [("1", 0), ("2", 1), ("3", 2)].map(|(p, i)| a.fx.synced_file(p, contents[i]));
    a.is_up_to_date();
    a.fx.server.relocate(one, ROOT, "2");
    a.fx.server.relocate(two, ROOT, "3");
    a.fx.server.relocate(three, ROOT, "1");

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["1", "2", "3"]);
    let read = |path| a.fx.fs.read(path).expect("file");
    assert_eq!(
        [read("1"), read("2"), read("3")],
        [b"three".to_vec(), b"one".to_vec(), b"two".to_vec()]
    );
    assert_eq!(
        ["1", "2", "3"].map(|p| a.node_of(p)),
        [Some(three), Some(one), Some(two)]
    );
    assert_eq!(a.fx.server.calls(), Vec::<String>::new(), "no download");
    a.assert_no_echo().await;
}

#[tokio::test]
async fn a_new_file_takes_the_name_of_a_deleted_one() {
    // Arrange
    let mut a = device();
    let old = a.fx.synced_file("f", SMALL);
    a.is_up_to_date();
    a.fx.server.remove(old);
    let (new, _) = a.fx.server.add_file(ROOT, "f", LARGE);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.fx.fs.trashed(), ["f"]);
    assert_eq!(a.node_of("f"), Some(new));
    a.fx.assert_synced("f");
}

#[tokio::test]
async fn a_moved_folder_keeps_its_files_and_their_nodes() {
    // Arrange
    let mut a = device();
    let d = a.fx.synced_folder("d");
    let sub = a.fx.synced_folder("d/sub");
    let file = a.fx.synced_file("d/sub/f", LARGE);
    a.is_up_to_date();
    let x = a.fx.server.add_folder(ROOT, "x");
    a.fx.server.relocate(d, x, "e");

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["x", "x/e", "x/e/sub", "x/e/sub/f"]);
    assert_eq!(a.node_of("x/e"), Some(d));
    assert_eq!(a.node_of("x/e/sub"), Some(sub));
    assert_eq!(a.node_of("x/e/sub/f"), Some(file));
    assert_eq!(a.fx.server.calls(), Vec::<String>::new(), "no download");
    a.assert_no_echo().await;
}

#[tokio::test]
async fn a_folder_goes_into_the_one_that_was_in_it() {
    // Arrange
    let mut a = device();
    let outer = a.fx.synced_folder("outer");
    let inner = a.fx.synced_folder("outer/inner");
    let file = a.fx.synced_file("outer/f", SMALL);
    a.is_up_to_date();
    a.fx.server.relocate(inner, ROOT, "inner");
    a.fx.server.relocate(outer, inner, "outer");

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["inner", "inner/outer", "inner/outer/f"]);
    assert_eq!(a.node_of("inner/outer/f"), Some(file));
}

#[tokio::test]
async fn an_edit_and_a_move_of_one_file_are_both_applied() {
    // Arrange
    let mut a = device();
    let d = a.fx.synced_folder("d");
    let file = a.fx.synced_file("d/f", SMALL);
    a.is_up_to_date();
    a.fx.server.edit(file, LARGE);
    a.fx.server.relocate(file, d, "g");
    a.fx.server.relocate(d, ROOT, "e");

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["e", "e/g"]);
    assert_eq!(a.node_of("e/g"), Some(file));
    a.fx.assert_synced("e/g");
}

#[tokio::test]
async fn excluded_paths_are_ignored_and_a_file_that_becomes_one_leaves() {
    // Arrange
    let mut a = device();
    let file = a.fx.synced_file("report", SMALL);
    a.is_up_to_date();
    a.fx.server.add_file(ROOT, "scratch.tmp", SMALL);
    let before = a.pull().await;
    let ignored = a.paths();

    // Act
    a.fx.server.relocate(file, ROOT, "report.tmp");
    let waiting = a.pull().await;

    // Assert
    assert_eq!((before, waiting), (0, 0));
    assert_eq!(ignored, ["report"]);
    assert_eq!(a.fx.fs.trashed(), ["report"]);
    assert!(a.fx.entry("report").is_none());
}

#[tokio::test]
async fn a_name_in_another_case_is_a_move_on_every_disk() {
    for case_insensitive in [true, false] {
        // Arrange
        let mut a = with(fixture_on(case_insensitive));
        let folder = a.fx.synced_folder("docs");
        let file = a.fx.synced_file("docs/f", SMALL);
        a.is_up_to_date();
        a.fx.server.relocate(folder, ROOT, "Docs");
        a.fx.server.relocate(file, folder, "F");

        // Act
        let waiting = a.pull().await;

        // Assert
        assert_eq!(waiting, 0, "{case_insensitive}");
        assert_eq!(a.paths(), ["Docs", "Docs/F"], "{case_insensitive}");
        assert_eq!(a.node_of("Docs/F"), Some(file));
        assert_eq!(a.fx.server.calls(), Vec::<String>::new(), "no download");
        a.assert_no_echo().await;
    }
}

#[tokio::test]
async fn two_local_folders_of_one_node_become_one_when_it_is_renamed() {
    // Arrange: on this disk `D` and `d` are two folders.
    let mut a = device();
    let node = a.fx.synced_folder("D");
    let upper = a.fx.synced_file("D/upper", SMALL);
    a.fx.fs.add_dir("d");
    a.fx.fs.add_file("d/lower", LARGE);
    a.fx.changes(&["d", "d/lower"]).await;
    let both = a.fx.index.find_by_node(a.fx.pair_id, node);
    assert_eq!(both.expect("entries").len(), 2, "the case of this test");
    let lower = a.node_of("d/lower").expect("node");
    a.is_up_to_date();
    a.fx.server.relocate(node, ROOT, "E");

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.node_of("E/upper"), Some(upper));
    assert_eq!(a.node_of("E/lower"), Some(lower));
    assert_eq!(a.fx.fs.read("E/lower").expect("file"), LARGE);
    assert!(a.fx.server.node(lower).is_some());
}

#[tokio::test]
async fn a_folder_that_was_deleted_and_came_back_is_listed_again() {
    // Arrange: the tombstone waits, because a file in the folder has a change of its own.
    let mut a = device();
    let folder = a.fx.synced_folder("d");
    let sub = a.fx.synced_folder("d/sub");
    let kept = a.fx.synced_file("d/kept", SMALL);
    a.fx.synced_file("d/sub/gone", SMALL);
    a.fx.synced_file("d/gone later", SMALL);
    a.is_up_to_date();
    for path in ["d/kept", "d/gone later"] {
        a.set_state(path, EntryState::Dirty);
    }
    let nodes = [folder, sub, kept].map(|id| (id, a.fx.server.node(id).expect("node")));
    a.fx.server.remove(folder);
    let waiting = a.pull().await;

    // Act: the server revives the folder without the two files that were deleted with it.
    for (id, node) in nodes {
        a.fx.server.put_back(id, node);
    }
    for path in ["d/kept", "d/gone later"] {
        a.set_state(path, EntryState::Synced);
    }
    let (new, _) = a.fx.server.add_file(sub, "new", LARGE);
    let left = a.pull().await;

    // Assert
    assert_eq!((waiting, left), (1, 0));
    assert_eq!(a.paths(), ["d", "d/kept", "d/sub", "d/sub/new"]);
    assert_eq!(a.fx.fs.trashed(), ["d/sub/gone", "d/sub", "d/gone later"]);
    assert_eq!(a.node_of("d/sub/new"), Some(new));
}
