use super::{Fixture, fixture};
use crate::local_changes::Rules;
use crate::local_changes::scanner::{ScanReport, scan};
use crate::local_index::EntryState;
use crate::platform_fs::PlatformFs;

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
