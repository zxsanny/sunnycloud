//! A sync root on real NTFS with a junction in it.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sunnycloud_daemon::platform_fs::PlatformFs;
use sunnycloud_daemon::platform_fs::windows::{WindowsDir, WindowsFs};

pub fn junction(link: &Path, target: &Path) {
    let made = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .args([link, target])
        .output()
        .expect("run mklink");
    assert!(made.status.success(), "mklink /J: {made:?}");
}

pub struct Tree {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub outside: PathBuf,
    pub dir: WindowsDir,
}

/// `root/real/`, `root/link` (a junction to `outside/`) and `outside/secret.txt`.
pub fn tree() -> Tree {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path().join("root");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(root.join("real")).expect("real dir");
    fs::create_dir(&outside).expect("outside dir");
    fs::write(outside.join("secret.txt"), b"secret").expect("secret");
    junction(&root.join("link"), &outside);
    let dir = WindowsFs.open_root(&root).expect("open the sync root");
    Tree {
        _tmp: tmp,
        root,
        outside,
        dir,
    }
}

pub fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The same folder through this machine's administrative share.
pub fn as_share(path: &Path) -> PathBuf {
    let verbatim = path.canonicalize().expect("path");
    let local = verbatim
        .to_str()
        .expect("utf-8")
        .trim_start_matches(r"\\?\")
        .replacen(':', "$", 1);
    PathBuf::from(format!(r"\\localhost\{local}"))
}
