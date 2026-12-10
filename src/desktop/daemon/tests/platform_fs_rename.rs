//! Moves, new folders and leftover temp files on the real disk of every system.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

#[cfg(target_os = "linux")]
use sunnycloud_daemon::platform_fs::linux::LinuxFs as DiskFs;
#[cfg(windows)]
use sunnycloud_daemon::platform_fs::windows::WindowsFs as DiskFs;
use sunnycloud_daemon::platform_fs::{EntryKind, FsError, PlatformFs, TempFile};

fn is_taken(result: &Result<(), FsError>) -> bool {
    matches!(result, Err(FsError::Io(e)) if e.kind() == ErrorKind::AlreadyExists)
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().into_string().expect("name"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_move_keeps_the_file_and_never_replaces_another_one() {
    // Arrange
    let tmp = tempfile::tempdir().expect("temp dir");
    let at = |name: &str| tmp.path().join(name);
    fs::create_dir_all(at("d/in")).expect("folders");
    fs::write(at("d/in/x"), b"x").expect("x");
    fs::write(at("a"), b"a").expect("a");
    fs::write(at("taken"), b"taken").expect("taken");
    let disk = DiskFs::new();
    let root = disk.open_root(tmp.path()).expect("root");
    let before = disk.stat_no_follow(&root, "a").expect("stat");

    // Act
    let over_file = disk.rename_new(&root, "a", "taken");
    let over_folder = disk.rename_new(&root, "a", "d");
    let folder_over_file = disk.rename_new(&root, "d", "taken");
    disk.rename_new(&root, "a", "d/B").expect("file");
    disk.rename_new(&root, "d/B", "d/b")
        .expect("other spelling");
    disk.rename_new(&root, "d", "e").expect("folder");

    // Assert
    assert!(is_taken(&over_file), "{over_file:?}");
    assert!(is_taken(&over_folder), "{over_folder:?}");
    assert!(is_taken(&folder_over_file), "{folder_over_file:?}");
    assert_eq!(names(tmp.path()), ["e", "taken"]);
    assert_eq!(names(&at("e")), ["b", "in"]);
    assert_eq!(fs::read(at("taken")).expect("taken"), b"taken");
    assert_eq!(fs::read(at("e/in/x")).expect("x"), b"x");
    assert_eq!(disk.stat_no_follow(&root, "e/b").expect("stat"), before);
}

#[test]
fn a_sealed_temp_file_looks_the_same_once_it_is_in_place() {
    // Arrange
    let tmp = tempfile::tempdir().expect("temp dir");
    let disk = DiskFs::new();
    let root = disk.open_root(tmp.path()).expect("root");
    let made = disk.create_dir(&root, "d").expect("folder");
    let again = disk.create_dir(&root, "d").map(drop);
    let temp = disk.create_new_in(&root, "d/f").expect("temp");
    temp.write_all_at(0, b"content").expect("write");

    // Act
    let sealed = temp.seal(Some(1_600_000_000_123_456_700)).expect("seal");
    disk.rename_over_in(&root, temp, "d/f").expect("rename");

    // Assert
    assert_eq!(made.kind, EntryKind::Dir);
    assert!(is_taken(&again), "{again:?}");
    assert_eq!(sealed.mtime_ns, 1_600_000_000_123_456_700);
    assert_eq!(disk.stat_no_follow(&root, "d/f").expect("stat"), sealed);
}

#[test]
fn only_temp_files_of_the_daemon_are_removed() {
    // Arrange
    let tmp = tempfile::tempdir().expect("temp dir");
    let disk = DiskFs::new();
    let root = disk.open_root(tmp.path()).expect("root");
    fs::write(tmp.path().join("mine"), b"mine").expect("file");
    let temp = disk.create_new_in(&root, "x").expect("temp");
    let left = temp.name().to_owned();
    drop(temp);

    // Act
    let refused = disk.remove_stale_temp(&root, "mine");
    disk.remove_stale_temp(&root, &left).expect("remove");

    // Assert
    assert!(refused.is_err());
    assert_eq!(names(tmp.path()), ["mine"]);
}
