#![cfg(windows)]

//! The Windows `trash` against the real recycle bin.

#[path = "support/windows.rs"]
mod support;

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sunnycloud_daemon::platform_fs::windows::WindowsFs;
use sunnycloud_daemon::platform_fs::{FsError, PlatformFs};
use support::{as_share, names_in, tree};

/// The recycle bin's record of `original`: its `$I` file holds the original path, its `$R` file the content.
fn take_from_recycle_bin(original: &Path) -> Option<Vec<u8>> {
    let drive = original.to_str()?.get(..3)?.to_owned();
    for bin in fs::read_dir(format!("{drive}$Recycle.Bin")).ok()?.flatten() {
        // Another user's bin is not readable, and need not be.
        let Ok(items) = fs::read_dir(bin.path()) else {
            continue;
        };
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix("$I") else {
                continue;
            };
            let record = fs::read(item.path()).expect("record");
            let units: Vec<u16> = record[28..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|u| *u != 0)
                .collect();
            if Path::new(&String::from_utf16_lossy(&units)) == original {
                let data = bin.path().join(format!("$R{rest}"));
                let content = fs::read(&data).expect("recycled content");
                fs::remove_file(data).expect("clean up the content");
                fs::remove_file(item.path()).expect("clean up the record");
                return Some(content);
            }
        }
    }
    None
}

#[test]
fn trash_moves_the_file_to_the_recycle_bin_with_its_original_path() {
    // Arrange
    let t = tree();
    let name = format!("{}.html", uuid::Uuid::new_v4().simple());
    let companion = name.replace(".html", "_files");
    fs::write(t.root.join("real").join(&name), b"precious").expect("file");
    fs::create_dir(t.root.join("real").join(&companion)).expect("companion");
    let verbatim = t
        .root
        .join("real")
        .join(&name)
        .canonicalize()
        .expect("path");
    let original = PathBuf::from(
        verbatim
            .to_str()
            .expect("utf-8")
            .trim_start_matches(r"\\?\"),
    );

    // Act
    WindowsFs
        .trash(&t.dir, &format!("real/{name}"))
        .expect("trash");

    // Assert
    assert_eq!(
        names_in(&t.root.join("real")),
        [companion],
        "only the named file leaves; the shell would take an HTML file's folder along"
    );
    assert_eq!(
        take_from_recycle_bin(&original).as_deref(),
        Some(&b"precious"[..])
    );
}

#[test]
fn trash_of_an_absent_file_is_not_found_and_of_a_held_one_keeps_it() {
    // Arrange
    let t = tree();
    let path = t.root.join("real/held.txt");
    fs::write(&path, b"held").expect("seed");
    let _holder = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .expect("exclusive lock");

    // Act
    let absent = WindowsFs.trash(&t.dir, "real/absent.txt");
    let held = WindowsFs.trash(&t.dir, "real/held.txt");

    // Assert
    assert!(absent.expect_err("absent").is_not_found());
    assert!(matches!(held, Err(FsError::Locked)), "{held:?}");
    assert_eq!(names_in(&t.root.join("real")), ["held.txt"]);
}

#[test]
fn trash_takes_a_read_only_file_and_an_empty_directory_but_no_directory_with_content() {
    // Arrange
    let t = tree();
    let real = t.root.join("real");
    fs::write(real.join("fixed.txt"), b"fixed").expect("file");
    let mut permissions = fs::metadata(real.join("fixed.txt"))
        .expect("meta")
        .permissions();
    permissions.set_readonly(true);
    fs::set_permissions(real.join("fixed.txt"), permissions).expect("read-only");

    // Act
    let full = WindowsFs.trash(&t.dir, "real");
    let read_only = WindowsFs.trash(&t.dir, "real/fixed.txt");
    let left = names_in(&real);
    let empty = WindowsFs.trash(&t.dir, "real");

    // Assert
    assert!(
        matches!(&full, Err(FsError::Io(e)) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty),
        "{full:?}"
    );
    read_only.expect("a read-only file");
    assert!(left.is_empty(), "left behind: {left:?}");
    empty.expect("an empty directory");
    assert_eq!(names_in(&t.root), ["link"]);
}

/// A network path has no recycle bin. `\\localhost\C$` is one that needs no second machine.
#[test]
#[ignore = "needs an administrator token: the C$ share"]
fn trash_without_a_recycle_bin_is_refused_and_keeps_the_file() {
    // Arrange
    let t = tree();
    fs::write(t.root.join("real/keep.txt"), b"keep").expect("file");
    let root = WindowsFs.open_root(&as_share(&t.root)).expect("the share");

    // Act
    let refused = WindowsFs.trash(&root, "real/keep.txt");

    // Assert
    assert!(
        matches!(refused, Err(FsError::TrashUnavailable)),
        "{refused:?}"
    );
    assert_eq!(
        fs::read(t.root.join("real/keep.txt")).expect("kept"),
        b"keep"
    );
}

/// Run by hand with `SC_SMALL_BIN_DIR`, an empty folder on a volume whose recycle bin is smaller than 8 MiB: the shell
/// deletes an item that does not fit for good, which must never happen here.
#[test]
#[ignore = "needs SC_SMALL_BIN_DIR: a folder on a volume whose recycle bin holds less than 8 MiB"]
fn trash_of_a_file_too_large_for_the_recycle_bin_never_deletes_it() {
    // Arrange
    let base = std::env::var_os("SC_SMALL_BIN_DIR").expect("SC_SMALL_BIN_DIR");
    let path = Path::new(&base).join("large.bin");
    fs::write(&path, vec![7u8; 8 << 20]).expect("file");
    let root = WindowsFs.open_root(Path::new(&base)).expect("root");

    // Act
    let refused = WindowsFs.trash(&root, "large.bin");

    // Assert
    assert!(
        matches!(refused, Err(FsError::TrashUnavailable)),
        "{refused:?}; still there: {}",
        path.exists()
    );
    assert_eq!(
        names_in(Path::new(&base)),
        ["large.bin"],
        "nothing else left"
    );
    assert_eq!(fs::read(&path).expect("kept").len(), 8 << 20);
}
