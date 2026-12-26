//! A new pair, and a pair whose index was lost: both know nothing.

use super::*;
use crate::local_index::Problem;

/// 30 files only here, 10 that are the same, 10 that differ and 10 only on the server, in two folders each.
fn two_trees() -> Device {
    let mut a = device();
    let [docs, sub] = ["docs", "docs/sub"].map(|path| {
        a.fx.fs.add_dir(path);
        path
    });
    let server_docs = a.fx.server.add_folder(ROOT, docs);
    let server_sub = a.fx.server.add_folder(server_docs, "sub");
    for i in 0..30 {
        a.fx.fs.add_file(&format!("{sub}/mine {i}"), LARGE);
    }
    for i in 0..10 {
        let (folder, parent) = [(docs, server_docs), (sub, server_sub)][i % 2];
        let same = format!("the same content {i}");
        a.fx.fs
            .add_file(&format!("{folder}/same {i}"), same.as_bytes());
        let server = &a.fx.server;
        server.add_file(parent, &format!("same {i}"), same.as_bytes());
        let (mine, theirs) = (format!("mine {i}"), format!("theirs {i}"));
        a.fx.fs
            .add_file(&format!("{folder}/differs {i}"), mine.as_bytes());
        server.add_file(parent, &format!("differs {i}"), theirs.as_bytes());
        server.add_file(parent, &format!("theirs {i}"), theirs.as_bytes());
    }
    a.owes(MergeKind::KeepAll);
    a
}

fn assert_merged(a: &Device, calls: &[String]) {
    let names = a.fx.server.names();
    let copies = names.iter().filter(|n| n.ends_with("(conflict)")).count();
    assert_eq!(copies, 10);
    assert_eq!(names.len(), 2 + 30 + 10 + 10 + 10 + 10, "{names:?}");
    let sent = |name: &str| calls.iter().filter(|call| call.ends_with(name)).count();
    for i in 0..10 {
        assert_eq!(sent(&format!(" same {i}")), 0, "nothing is sent for it");
        assert_eq!(sent(&format!("stage differs {i}")), 1);
        let folder = ["docs", "docs/sub"][i % 2];
        let read = |name: &str| a.fx.fs.read(&format!("{folder}/{name}"));
        assert_eq!(read(&format!("differs {i}")), read(&format!("theirs {i}")));
        assert_eq!(
            read(&format!("differs {i} (conflict)")),
            Some(format!("mine {i}").into_bytes())
        );
    }
    assert_eq!(a.paths().len(), names.len());
    assert!(calls.iter().all(|call| !call.starts_with("delete")));
    assert!(a.fx.fs.trashed().is_empty());
}

/// AC-1, AC-4.
#[tokio::test]
async fn two_trees_become_one_and_only_what_the_server_does_not_have_is_sent() {
    // Arrange
    let mut a = two_trees();

    // Act
    a.settle().await;

    // Assert
    assert_merged(&a, &a.fx.server.calls());
    a.assert_no_echo().await;
}

#[tokio::test]
async fn many_folders_are_listed_eight_at_a_time_and_made_with_what_is_in_them() {
    // Arrange
    let mut a = device();
    let mut expected = BTreeMap::new();
    for i in 0..20 {
        let folder = a.fx.server.add_folder(ROOT, &format!("folder {i}"));
        let sub = a.fx.server.add_folder(folder, "sub");
        let data = format!("content {i}").into_bytes();
        a.fx.server.add_file(sub, "file", &data);
        expected.insert(format!("folder {i}/sub/file"), data);
    }
    a.owes(MergeKind::KeepAll);
    a.fx.server.listings();

    // Act
    a.merge().await;
    let compared = a.fx.server.listings();
    let waiting = a.pull().await;
    let made = a.fx.server.listings();

    // Assert: the root has ten pages.
    assert_eq!(compared, (8, 10 + 20 + 20));
    assert_eq!(made, (8, 20 + 20), "no folder is asked for twice");
    assert_eq!(waiting, 0);
    assert_eq!(a.contents(), expected);
}

#[tokio::test]
async fn a_folder_that_is_gone_when_it_is_listed_ahead_does_not_hold_the_others() {
    // Arrange
    let mut a = device();
    let folders: Vec<_> = (0..4)
        .map(|i| a.fx.server.add_folder(ROOT, &format!("folder {i}")))
        .collect();
    a.owes(MergeKind::KeepAll);
    a.merge().await;
    a.fx.server.remove(folders[2]);

    // Act
    a.pull().await;

    // Assert
    let made = |i: usize| a.paths().contains(&format!("folder {i}"));
    assert_eq!([0, 1, 2, 3].map(made), [true, true, false, true]);
}

/// AC-3.
#[tokio::test]
async fn a_merge_that_is_stopped_goes_on_where_it_was() {
    // Arrange
    let mut a = two_trees();
    a.fx.server.break_listing_after(Some(3));
    let no_listing = a.try_merge().await;
    a.fx.server.break_listing_after(None);
    a.fx.server.stop_hashing_after(Some(15));

    // Act
    let stopped = a.try_merge().await;
    a.restart().await;
    let before = a.fx.fs.opened().len();
    a.fx.server.stop_hashing_after(None);
    a.merge().await;
    let read_again = a.fx.fs.opened().split_off(before);
    a.pull().await;
    a.restart().await;
    for _ in 0..3 {
        a.rescan().await;
        a.restart().await;
        a.pull().await;
    }

    // Assert
    assert!(no_listing.is_err() && stopped.is_err());
    let same = read_again.iter().filter(|p| p.contains("same")).count();
    assert!(
        same < 10,
        "what was linked is not read again: {read_again:?}"
    );
    assert_merged(&a, &a.fx.server.calls());
}

/// AC-2.
#[tokio::test]
async fn the_server_version_takes_the_place_only_after_the_local_one_is_sent() {
    // Arrange
    let mut a = device();
    a.fx.fs.add_file("a", b"mine");
    a.fx.server.add_file(ROOT, "a", b"theirs");
    a.owes(MergeKind::KeepAll);

    // Act
    a.merge().await;
    let waiting = a.pull().await;
    let before = a.contents();
    a.fx.server.set_offline(true);
    let offline = a.fx.try_changes(&["a"]).await;
    let while_offline = a.contents();
    a.fx.server.set_offline(false);
    a.rescan().await;
    let sent = a.contents();
    a.pull().await;

    // Assert
    let mine = files(&[("a", b"mine")]);
    assert_eq!(waiting, 1);
    assert!(offline.is_err());
    assert_eq!([&before, &while_offline, &sent], [&mine; 3]);
    let both = files(&[("a", b"theirs"), ("a (conflict)", b"mine")]);
    assert_eq!(a.contents(), both);
}

/// AC-5.
#[tokio::test]
async fn files_whose_names_differ_only_in_case_are_both_kept() {
    // Arrange
    let mut a = device();
    a.fx.fs.add_file("A.txt", b"upper");
    a.fx.fs.add_file("a.txt", b"lower");
    let (lower, _) = a.fx.server.add_file(ROOT, "a.txt", b"lower");
    a.owes(MergeKind::KeepAll);

    // Act
    a.settle().await;

    // Assert
    assert_eq!(a.node_of("a.txt"), Some(lower));
    let both = files(&[("A.txt (conflict)", b"upper"), ("a.txt", b"lower")]);
    assert_eq!(a.contents(), both);
    assert_eq!(a.fx.server.names(), ["A.txt (conflict)", "a.txt"]);
}

#[tokio::test]
async fn another_spelling_and_an_escaped_name_are_the_same_file() {
    // Arrange: a disk with the rules of Windows.
    let mut a = with(fixture_on(true));
    let folder = a.fx.server.add_folder(ROOT, "What?");
    a.fx.server.add_file(folder, "Read:me", SMALL);
    a.fx.server.add_file(folder, "notes", SMALL);
    a.fx.fs.add_dir("What%3F");
    a.fx.fs.add_file("What%3F/Read%3Ame", SMALL);
    a.fx.fs.add_file("What%3F/NOTES", SMALL);
    a.owes(MergeKind::KeepAll);

    // Act
    a.settle().await;

    // Assert
    assert_eq!(a.fx.server.calls(), Vec::<String>::new());
    assert_eq!(a.paths(), ["What%3F", "What%3F/NOTES", "What%3F/Read%3Ame"]);
    let name = a.fx.entry("What%3F/Read%3Ame").expect("entry");
    assert_eq!(name.server_name(), "Read:me");
}

#[tokio::test]
async fn nothing_is_sent_or_applied_before_the_merge_and_a_paused_pair_keeps_owing_it() {
    // Arrange
    let mut a = device();
    a.fx.fs.add_file("mine", SMALL);
    a.fx.server.add_file(ROOT, "theirs", SMALL);
    a.owes(MergeKind::KeepAll);
    let (index, pair_id) = (a.fx.index.clone(), a.fx.pair_id);
    let set = |state| index.set_pair_state(pair_id, state, None).expect("state");

    // Act
    a.poll();
    let applied = a.apply().await;
    let before = (a.paths(), a.fx.sends());
    set(PairState::Paused);
    let paused = a.try_merge().await.expect("no error");
    let owed = index.get_pair(pair_id).expect("index").expect("pair");
    set(PairState::Active);
    a.settle().await;
    let again = a.try_merge().await.expect("no error");

    // Assert
    assert_eq!(applied.waiting, 0);
    assert_eq!(before, (vec!["mine".to_owned()], false));
    assert!(!paused && !again);
    assert_eq!(owed.merge_owed, Some(MergeKind::KeepAll));
    assert_eq!(a.paths(), ["mine", "theirs"]);
}

#[tokio::test]
async fn what_the_rules_exclude_is_neither_linked_nor_fetched() {
    // Arrange
    let mut a = device();
    let cache = a.fx.server.add_folder(ROOT, "~$cache");
    a.fx.server.add_file(cache, "below", SMALL);
    a.fx.server.add_file(ROOT, "a.tmp", SMALL);
    a.fx.fs.add_file("a.tmp", SMALL);
    a.owes(MergeKind::KeepAll);

    // Act
    a.merge().await;
    a.pull().await;

    // Assert
    assert_eq!(a.paths(), ["a.tmp"]);
    assert_eq!(a.fx.entry("a.tmp"), None);
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_left_to_the_pair_worker() {
    // Arrange
    let mut a = device();
    a.fx.fs.add_file("a", SMALL);
    a.fx.server.add_file(ROOT, "a", b"theirs");
    a.fx.fs.lock_file("a");
    a.owes(MergeKind::KeepAll);

    // Act
    a.merge().await;
    let waiting = a.pull().await;
    a.fx.fs.unlock_file("a");
    a.rescan().await;
    a.pull().await;

    // Assert
    assert_eq!(waiting, 1);
    let both = files(&[("a", b"theirs"), ("a (conflict)", SMALL)]);
    assert_eq!(a.contents(), both);
}

#[tokio::test]
async fn a_file_where_the_server_has_a_folder_stays_and_is_listed_as_a_problem() {
    // Arrange
    let mut a = device();
    a.fx.fs.add_dir("a");
    a.fx.server.add_file(ROOT, "a", SMALL);
    a.owes(MergeKind::KeepAll);

    // Act
    a.merge().await;
    a.rescan().await;
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 1);
    assert_eq!(a.paths(), ["a"]);
    let problem = a.fx.entry("a").expect("entry").problem;
    assert_eq!(problem, Some(Problem::NameConflict));
}
