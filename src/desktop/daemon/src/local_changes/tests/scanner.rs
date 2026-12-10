use ipc_schema::SkipReason;

use super::{Fixture, fixture};
use crate::local_changes::Rules;
use crate::local_changes::scanner::{ScanReport, scan};
use crate::local_index::EntryState;
use crate::platform_fs::{EntryKind, PlatformFs};

fn changed(f: &Fixture, rules: &str) -> (Vec<String>, ScanReport) {
    let root = f.fs.open_root("/pair".as_ref()).expect("root");
    let rules = Rules::parse(rules, false).expect("rules");
    let entries = f.index.entries(f.pair_id).expect("entries");
    let report = scan(&f.fs, &root, &rules, "", entries).expect("scan");
    let mut paths: Vec<String> = report.changed.iter().map(|(p, _)| p.clone()).collect();
    paths.sort();
    (paths, report)
}

#[test]
fn only_what_differs_from_the_index_is_reported() {
    // Arrange
    let f = fixture();
    f.fs.add_dir("d");
    for path in ["same", "edited", "gone", "d/same", "unfinished", "evicted"] {
        f.fs.add_file(path, b"one");
        let state = match path {
            "unfinished" => EntryState::Dirty,
            "evicted" => EntryState::SkippedPlaceholder,
            _ => EntryState::Synced,
        };
        f.index_path(path, state);
    }
    f.index_path("d", EntryState::Synced);
    f.fs.edit_file("edited", b"two", 5);
    let root = f.fs.open_root("/pair".as_ref()).expect("root");
    f.fs.trash(&root, "gone").expect("remove");
    f.fs.add_file("d/new", b"new");

    // Act
    let (paths, _) = changed(&f, "");

    // Assert
    assert_eq!(paths, ["d/new", "edited", "evicted", "gone", "unfinished"]);
}

#[test]
fn files_that_are_only_in_a_cloud_are_listed_and_never_opened() {
    // Arrange
    let f = fixture();
    for path in ["known", "evicted now", "unknown"] {
        f.fs.add_file(path, b"one");
        f.fs.set_kind(path, EntryKind::Placeholder);
    }
    f.index_path("known", EntryState::SkippedPlaceholder);
    f.index_path("evicted now", EntryState::Synced);

    // Act
    let (paths, report) = changed(&f, "");

    // Assert
    assert_eq!(paths, ["evicted now"], "once, so that its entry is marked");
    let listed: Vec<_> = report.skipped.into_iter().collect();
    let expected = ["evicted now", "known", "unknown"];
    assert_eq!(
        listed,
        expected.map(|path| (path.to_owned(), SkipReason::Placeholder))
    );
    assert!(f.fs.opened().is_empty());
}

#[test]
fn what_is_in_a_folder_that_is_only_in_a_cloud_is_not_gone() {
    // Arrange
    let f = fixture();
    f.fs.add_dir("box");
    f.fs.add_file("box/in", b"one");
    f.index_path("box/in", EntryState::Synced);
    f.fs.remove("box");
    f.fs.add_file("box", b"");
    f.fs.set_kind("box", EntryKind::Placeholder);

    // Act
    let (paths, _) = changed(&f, "");

    // Assert
    assert!(paths.is_empty(), "{paths:?}");
}

#[test]
fn what_is_not_a_file_or_folder_is_listed_with_its_reason() {
    // Arrange
    let f = fixture();
    let kinds = [
        ("fifo", EntryKind::Fifo, SkipReason::SpecialFile),
        ("junction", EntryKind::Junction, SkipReason::Junction),
        ("socket", EntryKind::Socket, SkipReason::SpecialFile),
        ("symlink", EntryKind::Symlink, SkipReason::Symlink),
    ];
    for (path, kind, _) in kinds {
        f.fs.add_file(path, b"");
        f.fs.set_kind(path, kind);
    }
    f.fs.add_file("file", b"x");

    // Act
    let (paths, report) = changed(&f, "");

    // Assert
    assert_eq!(paths, ["file"]);
    let listed: Vec<_> = report.skipped.into_iter().collect();
    assert_eq!(
        listed,
        kinds.map(|(path, _, reason)| (path.to_owned(), reason))
    );
    assert!(f.fs.opened().is_empty());
}

#[test]
fn an_excluded_path_is_reported_neither_new_nor_gone() {
    // Arrange
    let f = fixture();
    f.fs.add_dir("build");
    f.fs.add_file("build/out", b"x");
    f.index_path("build", EntryState::Synced);
    f.index_path("build/out", EntryState::Synced);
    f.fs.add_file("gone.log", b"x");
    f.index_path("gone.log", EntryState::Synced);
    let root = f.fs.open_root("/pair".as_ref()).expect("root");
    f.fs.trash(&root, "gone.log").expect("remove");
    f.fs.trash(&root, "build/out").expect("remove");
    f.fs.add_file("new.log", b"x");
    f.fs.add_file("build/new", b"x");

    // Act
    let (paths, _) = changed(&f, "*.log\nbuild/\n");

    // Assert
    assert!(paths.is_empty(), "{paths:?}");
}
