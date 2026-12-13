#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::symlink;

use sunnycloud_daemon::platform_fs::unix::UnixFs;
use sunnycloud_daemon::platform_fs::{FsError, PlatformFs};

#[test]
fn what_is_deleted_goes_to_the_trash_and_replaces_nothing_there() {
    // Arrange
    let home = tempfile::tempdir().expect("home");
    let root = tempfile::tempdir().expect("root");
    let trash = home.path().join(".Trash");
    fs::create_dir(&trash).expect("trash");
    fs::write(trash.join("a.txt"), b"older").expect("older");
    fs::create_dir(root.path().join("d")).expect("folder");
    fs::write(root.path().join("d/a.txt"), b"newer").expect("file");
    let disk = UnixFs::new().with_home(home.path().to_path_buf());
    let dir = disk.open_root(root.path()).expect("root");

    // Act
    disk.trash(&dir, "d/a.txt").expect("file");
    disk.trash(&dir, "d").expect("folder");

    // Assert
    assert_eq!(fs::read(trash.join("a.txt")).expect("older"), b"older");
    assert_eq!(fs::read(trash.join("a 2.txt")).expect("newer"), b"newer");
    assert!(trash.join("d").is_dir() && !root.path().join("d").exists());
}

#[test]
fn a_folder_swapped_for_a_link_takes_nothing_from_outside_the_root() {
    // Arrange
    let home = tempfile::tempdir().expect("home");
    let root = tempfile::tempdir().expect("root");
    let outside = tempfile::tempdir().expect("outside");
    fs::create_dir(home.path().join(".Trash")).expect("trash");
    fs::write(outside.path().join("keep"), b"mine").expect("file");
    symlink(outside.path(), root.path().join("d")).expect("link");
    let disk = UnixFs::new().with_home(home.path().to_path_buf());
    let dir = disk.open_root(root.path()).expect("root");

    // Act
    let answer = disk.trash(&dir, "d/keep");

    // Assert
    assert!(
        matches!(answer, Err(FsError::EscapesRoot | FsError::Io(_))),
        "{answer:?}"
    );
    assert_eq!(
        fs::read(outside.path().join("keep")).expect("kept"),
        b"mine"
    );
}

/// Needs a second volume: `SC_OTHER_VOLUME=/Volumes/<name>`, for example of a disk image.
#[test]
#[ignore = "needs a second volume"]
fn another_volume_has_its_own_trash() {
    // Arrange
    let volume = std::env::var("SC_OTHER_VOLUME").expect("SC_OTHER_VOLUME");
    let root = tempfile::tempdir_in(volume).expect("root");
    fs::write(root.path().join("a"), b"x").expect("file");
    let disk = UnixFs::new();
    let dir = disk.open_root(root.path()).expect("root");

    // Act
    let answer = disk.trash(&dir, "a");

    // Assert
    assert!(answer.is_ok(), "{answer:?}");
    assert!(!root.path().join("a").exists());
}
