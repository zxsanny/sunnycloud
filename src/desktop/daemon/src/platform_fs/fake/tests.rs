use super::*;
use crate::platform_fs::TempFile;

#[test]
fn replaced_file_has_the_temp_content_and_no_temp_is_left() {
    // Arrange
    let fs = FakeFs::new();
    fs.add_dir("d");
    fs.add_file("d/a.txt", b"old");
    let root = fs.open_root(Path::new("/any")).expect("root");

    // Act
    let temp = fs.create_new_in(&root, "d/a.txt").expect("temp");
    temp.write_all_at(0, b"new content").expect("write");
    fs.rename_over_in(&root, temp, "d/a.txt").expect("rename");

    // Assert
    assert_eq!(fs.read("d/a.txt").expect("file"), b"new content");
    let dir = fs.open_dir(&root, "d").expect("dir");
    assert_eq!(fs.walk(&dir).expect("walk").entries.len(), 1);
}

#[test]
fn trash_records_the_path_or_reports_unavailable_and_keeps_the_file() {
    // Arrange
    let fs = FakeFs::new();
    fs.add_file("a.txt", b"x");
    fs.add_file("b.txt", b"y");
    let root = fs.open_root(Path::new("/any")).expect("root");

    // Act
    fs.trash(&root, "a.txt").expect("trash");
    fs.set_trash_unavailable(true);
    let refused = fs.trash(&root, "b.txt");

    // Assert
    assert_eq!(fs.trashed(), vec!["a.txt".to_owned()]);
    assert!(matches!(refused, Err(FsError::TrashUnavailable)));
    assert_eq!(fs.read("b.txt").expect("kept"), b"y");
}

#[test]
fn locked_file_and_hostile_names_are_refused_like_the_real_implementation() {
    // Arrange
    let fs = FakeFs::new();
    fs.add_file("a.txt", b"x");
    fs.lock_file("a.txt");
    let root = fs.open_root(Path::new("/any")).expect("root");

    // Act
    let locked = fs.open_for_read(&root, "a.txt");
    let escape = fs.create_new_in(&root, "../x");

    // Assert
    assert!(matches!(locked, Err(FsError::Locked)));
    assert!(matches!(escape, Err(FsError::EscapesRoot)));
}
