//! The real OS watcher on a real folder.

use std::fs;
use std::time::Duration;

#[cfg(target_os = "linux")]
use crate::local_changes::watcher::WatchFault;
use crate::local_changes::watcher::{Mailbox, watch};
use crate::platform_fs::PlatformFs;
#[cfg(target_os = "linux")]
use crate::platform_fs::linux::LinuxFs as NativeFs;
#[cfg(windows)]
use crate::platform_fs::windows::WindowsFs as NativeFs;

const QUIET: Duration = Duration::from_millis(300);

#[test]
fn scanning_and_reading_cause_no_hint_and_a_change_causes_one() {
    // Arrange
    let tmp = tempfile::tempdir().expect("root");
    fs::create_dir(tmp.path().join("sub")).expect("sub");
    fs::write(tmp.path().join("sub/a.txt"), b"one").expect("file");
    let mailbox = Mailbox::default();
    let _watch = watch(tmp.path(), mailbox.clone()).expect("watch");
    let native = NativeFs::new();
    let root = native.open_root(tmp.path()).expect("open root");

    // Act
    native.walk(&root).expect("walk");
    native
        .walk(&native.open_dir(&root, "sub").expect("sub"))
        .expect("walk sub");
    fs::read(tmp.path().join("sub/a.txt")).expect("read");
    std::thread::sleep(QUIET);
    let quiet = mailbox.take();
    fs::write(tmp.path().join("sub/a.txt"), b"two!").expect("edit");
    std::thread::sleep(QUIET);
    let edited = mailbox.take();

    // Assert. Listing a folder makes NTFS write its pending time stamp, which is reported as the folder itself.
    let touched: Vec<_> = quiet
        .paths
        .iter()
        .filter(|path| !(cfg!(windows) && *path == "sub"))
        .collect();
    assert!(touched.is_empty(), "{touched:?}");
    assert!(!quiet.rescan && quiet.fault.is_none());
    assert!(edited.paths.contains("sub/a.txt"), "{:?}", edited.paths);
}

/// Run by hand in a user namespace of its own, so the machine keeps its limit: `unshare -Ur sh -c 'echo 512 >
/// /proc/sys/user/max_inotify_watches; exec <test binary> used_up --ignored'`.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs a user namespace with 512 inotify watches"]
fn a_used_up_watch_limit_is_reported_at_the_start_and_for_a_folder_made_later() {
    // Arrange
    let limit = fs::read_to_string("/proc/sys/user/max_inotify_watches").expect("limit");
    assert_eq!(limit.trim(), "512");
    let (many, few) = (
        tempfile::tempdir().expect("many"),
        tempfile::tempdir().expect("few"),
    );
    for i in 0..600 {
        fs::create_dir(many.path().join(i.to_string())).expect("folder");
    }

    // Act
    let mailbox = Mailbox::default();
    let _watch = watch(few.path(), mailbox.clone()).expect("within the limit");
    for i in 0..600 {
        fs::create_dir(few.path().join(i.to_string())).expect("folder");
    }
    std::thread::sleep(QUIET);
    let at_start = watch(many.path(), Mailbox::default());

    // Assert
    assert!(matches!(at_start, Err(WatchFault::Limit)));
    assert_eq!(mailbox.take().fault, Some(WatchFault::Limit));
}
