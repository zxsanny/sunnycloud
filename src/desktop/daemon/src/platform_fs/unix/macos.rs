//! What macOS does differently (14 §5): an evicted file carries a dataless flag and a read of it would download
//! it, a mount flag tells a network volume, and cloud clients keep their folders in two places under the home folder.

use std::ffi::c_int;
use std::io;
use std::path::Path;

use rustix::fs::Stat;

const SF_DATALESS: u32 = 0x4000_0000;
/// `<sys/resource.h>`.
const IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES: c_int = 3;
const IOPOL_SCOPE_PROCESS: c_int = 0;
const IOPOL_MATERIALIZE_DATALESS_FILES_OFF: c_int = 1;
/// Under the home folder: iCloud Drive, and the folders of other File Provider clients.
const CLOUD_FOLDERS: [&str; 2] = ["Library/Mobile Documents", "Library/CloudStorage"];

unsafe extern "C" {
    fn setiopolicy_np(iotype: c_int, scope: c_int, policy: c_int) -> c_int;
}

/// Makes a read of an evicted file fail with `EDEADLK` instead of downloading it, for the whole process.
pub(super) fn never_download() {
    // SAFETY: takes three numbers.
    let answer = unsafe {
        setiopolicy_np(
            IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES,
            IOPOL_SCOPE_PROCESS,
            IOPOL_MATERIALIZE_DATALESS_FILES_OFF,
        )
    };
    if answer != 0 {
        let error = io::Error::last_os_error();
        tracing::error!(%error, "reading an evicted file may download it");
    }
}

pub(super) fn is_dataless(st: &Stat) -> bool {
    st.st_flags & SF_DATALESS != 0
}

pub(super) fn is_local(mount_flags: u32) -> bool {
    mount_flags & libc::MNT_LOCAL.cast_unsigned() != 0
}

/// `path` and `home` are real paths.
pub(super) fn is_cloud_folder(path: &Path, home: Option<&Path>) -> bool {
    home.is_some_and(|home| {
        CLOUD_FOLDERS
            .iter()
            .any(|folder| path.starts_with(home.join(folder)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_a_cloud_client_are_told_apart() {
        // Arrange
        let home = Path::new("/Users/a");
        let cloud = [
            "/Users/a/Library/Mobile Documents/com~apple~CloudDocs/x",
            "/Users/a/Library/CloudStorage/Dropbox",
        ];
        let own = ["/Users/a/Documents", "/Users/a/Library/Mobile Documents2"];

        // Act
        let answer = |path: &str| is_cloud_folder(Path::new(path), Some(home));

        // Assert
        assert!(cloud.into_iter().all(answer));
        assert!(!own.into_iter().any(answer));
    }
}
