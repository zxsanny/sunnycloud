use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;

use contracts::SkipReason;

use super::{open_file, printable};

fn path(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_regular_file_in_a_subfolder_is_read() {
    // Arrange
    let source = tempfile::tempdir().unwrap();
    fs::create_dir(source.path().join("a")).unwrap();
    fs::write(source.path().join("a/file.txt"), "content").unwrap();

    // Act
    let mut file = open_file(source.path(), &path(&["a", "file.txt"])).unwrap();

    // Assert
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    assert_eq!(text, "content");
}

#[test]
fn a_link_in_place_of_the_file_or_of_its_folder_is_not_followed() {
    // Arrange
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret"), "secret").unwrap();
    let source = tempfile::tempdir().unwrap();
    symlink(outside.path().join("secret"), source.path().join("file")).unwrap();
    symlink(outside.path(), source.path().join("folder")).unwrap();

    // Act
    let file = open_file(source.path(), &path(&["file"]));
    let below = open_file(source.path(), &path(&["folder", "secret"]));

    // Assert
    assert_eq!(file.unwrap_err(), SkipReason::Link);
    assert_eq!(below.unwrap_err(), SkipReason::Link);
}

#[test]
fn a_folder_in_place_of_the_file_is_refused() {
    // Arrange
    let source = tempfile::tempdir().unwrap();
    fs::create_dir(source.path().join("file")).unwrap();

    // Act
    let opened = open_file(source.path(), &path(&["file"]));

    // Assert
    assert_eq!(
        opened.unwrap_err(),
        SkipReason::Unreadable("not a regular file".to_owned())
    );
}

#[test]
fn a_shown_name_holds_no_terminal_command() {
    // Act
    let shown = printable("літо\u{1b}[2J\n\u{202e}gpj.exe");

    // Assert
    assert_eq!(shown, "літо\\u{1b}[2J\\u{a}\\u{202e}gpj.exe");
}
