#![allow(dead_code)]

use std::path::Path;

use sunnycloud_daemon::platform_fs::PlatformFs;
use sunnycloud_daemon::platform_fs::unix::{UnixDir, UnixFs};

/// Both resolution strategies: whatever `UnixFs::new` selects here, and the forced per-component fallback.
pub fn modes() -> [(&'static str, UnixFs); 2] {
    [
        ("auto", UnixFs::new()),
        ("component-walk", UnixFs::new().without_openat2()),
    ]
}

pub fn root_of(fs: &UnixFs, path: &Path) -> UnixDir {
    fs.open_root(path).expect("open the sync root")
}
