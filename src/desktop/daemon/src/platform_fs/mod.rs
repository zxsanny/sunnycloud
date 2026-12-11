//! The one file-system trait the daemon reads and writes through.
//!
//! Every `name` is a [`RelPath`]-shaped string (relative, `/`-separated, no `.`/`..`) resolved beneath a
//! directory handle; no path string ever reaches a write. Implementations: `linux::LinuxFs` (Linux),
//! `windows::WindowsFs` (Windows) and `fake::FakeFs` for unit tests of other modules.

mod error;
#[cfg(test)]
pub mod fake;
#[cfg(target_os = "linux")]
pub mod linux;
mod rel;
#[cfg(windows)]
pub mod windows;

#[cfg(target_os = "linux")]
pub use linux::LinuxFs as SystemFs;
#[cfg(windows)]
pub use windows::WindowsFs as SystemFs;

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub use error::FsError;
pub use rel::RelPath;
use sc_names::FsProfile;
use sync_core::FileSource;

/// Prefix of every temp file made by `create_new_in`, so scans and cleanup can recognise them.
pub const TEMP_PREFIX: &str = ".sunnycloud-tmp-";

/// Device and inode (volume and file index on Windows). Stable across renames on one volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    pub volume: u64,
    pub index: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
    /// Windows: a folder that leads to another folder.
    Junction,
    /// A file or folder whose content is only in somebody's cloud. Opening it would download it, so nothing but
    /// its name and attributes is ever read.
    Placeholder,
    Fifo,
    Socket,
    Device,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStat {
    pub kind: EntryKind,
    pub size: u64,
    /// Nanoseconds since the Unix epoch, saturating outside the `i64` range.
    pub mtime_ns: i64,
    pub id: FileId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub stat: FileStat,
}

/// The entries of one directory (not recursive; descend with `open_dir`).
#[derive(Debug, Default)]
pub struct DirListing {
    pub entries: Vec<DirEntry>,
    /// Entries whose name is not valid UTF-8; they are not listed and cannot be synced.
    pub unrepresentable: u64,
}

/// Refuses to let a path that is not a temp file be unlinked.
fn require_temp(name: &RelPath) -> Result<(), FsError> {
    if name.leaf().starts_with(TEMP_PREFIX) {
        Ok(())
    } else {
        Err(FsError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a temp file of the daemon",
        )))
    }
}

/// `mtime_ns` as the standard library wants it.
fn system_time(mtime_ns: i64) -> SystemTime {
    let distance = Duration::from_nanos(mtime_ns.unsigned_abs());
    let time = if mtime_ns < 0 {
        SystemTime::UNIX_EPOCH.checked_sub(distance)
    } else {
        SystemTime::UNIX_EPOCH.checked_add(distance)
    };
    time.unwrap_or(SystemTime::UNIX_EPOCH)
}

fn set_time(file: &std::fs::File, mtime_ns: Option<i64>) {
    if let Some(mtime_ns) = mtime_ns
        && let Err(error) = file.set_modified(system_time(mtime_ns))
    {
        tracing::warn!(%error, "the time of a downloaded file cannot be set");
    }
}

/// A freshly created, exclusively owned temp file next to its future target.
pub trait TempFile: Send + Sync {
    fn name(&self) -> &str;

    fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()>;

    /// Flushes the content and sets the modification time, if there is one. The answer is what the file looks like
    /// from now on, also under its final name. A file system may round the time, and one that refuses it does not
    /// fail the call: the content is worth more than its date.
    fn seal(&self, mtime_ns: Option<i64>) -> io::Result<FileStat>;
}

pub trait PlatformFs: Send + Sync {
    /// A directory handle. All operations resolve their `name` beneath one.
    type Dir: Send + Sync;
    type Temp: TempFile;
    type Source: FileSource + 'static;

    /// Opens the sync root. The root path is user-chosen and may itself go through symlinks.
    fn open_root(&self, path: &Path) -> Result<Self::Dir, FsError>;

    /// A handle for the directory `name` beneath `dir`; a symlink anywhere on the way is `EscapesRoot`.
    fn open_dir(&self, dir: &Self::Dir, name: &str) -> Result<Self::Dir, FsError>;

    /// Probe: create a lower-case random temp file in `root`, open it by its upper-cased name, delete it.
    fn is_case_insensitive(&self, root: &Self::Dir) -> Result<bool, FsError>;

    /// A network share reports no changes that other computers make.
    fn is_network(&self, root: &Self::Dir) -> Result<bool, FsError>;

    /// Creates, exclusively, a temp file named `TEMP_PREFIX` + random in the directory of `name`
    /// (the future target). Never truncates or reuses an existing file.
    fn create_new_in(&self, dir: &Self::Dir, name: &str) -> Result<Self::Temp, FsError>;

    /// Flushes `temp` and atomically renames it over `name`, which must be in the temp file's directory.
    /// The target shows the old or the new content at every moment.
    fn rename_over_in(&self, dir: &Self::Dir, temp: Self::Temp, name: &str) -> Result<(), FsError>;

    /// Removes a temp file that will not be renamed. This and `remove_stale_temp` are the only unlinks.
    fn discard_temp(&self, dir: &Self::Dir, temp: Self::Temp) -> Result<(), FsError>;

    /// Removes the file `name`, which a stopped daemon left. Any name without `TEMP_PREFIX` is refused.
    fn remove_stale_temp(&self, dir: &Self::Dir, name: &str) -> Result<(), FsError>;

    /// Creates the directory `name`; `AlreadyExists` when anything is there.
    fn create_dir(&self, dir: &Self::Dir, name: &str) -> Result<FileStat, FsError>;

    /// Gives the file or directory `from` the name `to`. Nothing is ever replaced: `AlreadyExists` when
    /// something else is there. On a case-insensitive directory `to` may be another spelling of `from`.
    fn rename_new(&self, dir: &Self::Dir, from: &str, to: &str) -> Result<(), FsError>;

    /// Moves `name` to the OS trash. Never unlinks: with no usable trash it returns `TrashUnavailable`
    /// and the file stays. A directory goes after its content: a non-empty one may be refused with
    /// `DirectoryNotEmpty`, because Windows cannot guarantee the content would be kept.
    fn trash(&self, dir: &Self::Dir, name: &str) -> Result<(), FsError>;

    /// The one path of a folder that can be reached by several.
    fn real_path(&self, path: &Path) -> Result<PathBuf, FsError> {
        Ok(path.canonicalize()?)
    }

    /// Which names this file system can hold.
    fn name_profile(&self) -> FsProfile;

    /// Whether a cloud client (OneDrive, iCloud, ...) already keeps this folder in step with its own cloud.
    fn is_cloud_managed(&self, path: &Path) -> Result<bool, FsError>;

    fn stat_no_follow(&self, dir: &Self::Dir, name: &str) -> Result<FileStat, FsError>;

    fn file_id(&self, dir: &Self::Dir, name: &str) -> Result<FileId, FsError> {
        Ok(self.stat_no_follow(dir, name)?.id)
    }

    /// Opens a regular file for shared read. Anything else (symlink, FIFO, directory) is refused.
    fn open_for_read(&self, dir: &Self::Dir, name: &str) -> Result<Self::Source, FsError>;

    fn walk(&self, dir: &Self::Dir) -> Result<DirListing, FsError>;

    /// What is in `folder` (empty: `root` itself).
    fn walk_folder(&self, root: &Self::Dir, folder: &str) -> Result<DirListing, FsError> {
        if folder.is_empty() {
            return self.walk(root);
        }
        self.walk(&self.open_dir(root, folder)?)
    }
}
