//! Windows [`PlatformFs`] for NTFS: every name is opened one component at a time, relative to a directory
//! handle and as the object it names (see `nt`), so a junction or symlink on the way is seen and refused
//! instead of followed. Deletes go to the recycle bin (see `trash`).

mod classify;
mod cloud;
mod nt;
mod recycle;
mod source;
mod trash;

use std::fs::File;
use std::io;
use std::os::windows::io::{AsHandle, BorrowedHandle, OwnedHandle};
use std::path::Path;

use sc_names::FsProfile;
use uuid::Uuid;
use windows_sys::Wdk::Storage::FileSystem::{FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_MODE,
    FILE_SHARE_READ,
};

use self::nt::{DIR_ACCESS, INSPECT_ACCESS, Info, Opening, SHARE_ALL, open_at};
pub use self::source::{WindowsSource, WindowsTemp};
use super::{
    DirEntry, DirListing, EntryKind, FileStat, FsError, PlatformFs, RelPath, TEMP_PREFIX,
    require_temp,
};

const PROFILE: FsProfile = FsProfile::WindowsNtfs;
const PROBE_PREFIX: &str = "sc-probe-";
const NAME_ATTEMPTS: u32 = 8;

#[derive(Debug)]
pub struct WindowsDir {
    handle: OwnedHandle,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsFs;

impl WindowsFs {
    pub fn new() -> Self {
        Self
    }
}

impl PlatformFs for WindowsFs {
    type Dir = WindowsDir;
    type Temp = WindowsTemp;
    type Source = WindowsSource;

    fn open_root(&self, path: &Path) -> Result<WindowsDir, FsError> {
        let handle = nt::open_root(path)?;
        require_dir(&nt::info(handle.as_handle())?)?;
        Ok(WindowsDir { handle })
    }

    fn open_dir(&self, dir: &WindowsDir, name: &str) -> Result<WindowsDir, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        let handle = open_dirs(dir, &rel, SHARE_ALL)?;
        Ok(WindowsDir { handle })
    }

    fn is_case_insensitive(&self, root: &WindowsDir) -> Result<bool, FsError> {
        let root = root.handle.as_handle();
        let lower = format!("{PROBE_PREFIX}{}", random_hex());
        let file = open_at(root, &lower, new_file())?;
        let found = match open_at(root, &lower.to_uppercase(), inspect()) {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        };
        nt::delete(file.as_handle())?;
        found
    }

    fn is_network(&self, root: &WindowsDir) -> Result<bool, FsError> {
        // As text: `Path` takes the whole share name for one prefix.
        let path = nt::final_path(root.handle.as_handle())?;
        Ok(path.as_os_str().to_string_lossy().starts_with(r"\\?\UNC\"))
    }

    fn create_new_in(&self, dir: &WindowsDir, name: &str) -> Result<WindowsTemp, FsError> {
        let target_dir = RelPath::parse(name, PROFILE)?.parent();
        let parent = open_dirs(dir, &target_dir, SHARE_ALL)?;
        for _ in 0..NAME_ATTEMPTS {
            let temp_name = format!("{TEMP_PREFIX}{}", random_hex());
            match open_at(parent.as_handle(), &temp_name, new_file()) {
                Ok(handle) => {
                    return Ok(WindowsTemp {
                        file: File::from(handle),
                        dir: target_dir,
                        name: temp_name,
                    });
                }
                Err(FsError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(FsError::Io(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no free temp name",
        )))
    }

    fn rename_over_in(
        &self,
        dir: &WindowsDir,
        temp: WindowsTemp,
        name: &str,
    ) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        if rel.parent() != temp.dir {
            return Err(FsError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the target is not in the temp file's directory",
            )));
        }
        temp.file.sync_all()?;
        let parent = open_dirs(dir, &temp.dir, SHARE_ALL)?;
        match nt::rename(
            temp.file.as_handle(),
            parent.as_handle(),
            rel.leaf(),
            nt::Existing::Replace,
        ) {
            // NTFS answers "access denied" for a target someone holds open without delete sharing.
            Err(FsError::PermissionDenied) if is_held(parent.as_handle(), rel.leaf()) => {
                Err(FsError::Locked)
            }
            other => other,
        }
    }

    fn discard_temp(&self, _dir: &WindowsDir, temp: WindowsTemp) -> Result<(), FsError> {
        nt::delete(temp.file.as_handle())
    }

    fn remove_stale_temp(&self, dir: &WindowsDir, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        require_temp(&rel)?;
        let parent = open_dirs(dir, &rel.parent(), SHARE_ALL)?;
        nt::delete(open_at(parent.as_handle(), rel.leaf(), removable())?.as_handle())
    }

    fn create_dir(&self, dir: &WindowsDir, name: &str) -> Result<FileStat, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        let parent = open_dirs(dir, &rel.parent(), SHARE_ALL)?;
        let made = open_at(
            parent.as_handle(),
            rel.leaf(),
            Opening {
                access: DIR_ACCESS,
                share: SHARE_ALL,
                create_new: true,
                options: FILE_DIRECTORY_FILE,
            },
        )?;
        Ok(nt::info(made.as_handle())?.stat())
    }

    fn rename_new(&self, dir: &WindowsDir, from: &str, to: &str) -> Result<(), FsError> {
        let (from, to) = (RelPath::parse(from, PROFILE)?, RelPath::parse(to, PROFILE)?);
        let old = open_dirs(dir, &from.parent(), SHARE_ALL)?;
        let new = open_dirs(dir, &to.parent(), SHARE_ALL)?;
        let moved = open_at(old.as_handle(), from.leaf(), removable())?;
        nt::rename(
            moved.as_handle(),
            new.as_handle(),
            to.leaf(),
            nt::Existing::Keep,
        )
    }

    fn trash(&self, dir: &WindowsDir, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        trash::trash(dir, &rel)
    }

    fn stat_no_follow(&self, dir: &WindowsDir, name: &str) -> Result<FileStat, FsError> {
        Ok(inspect_name(dir, name)?.stat())
    }

    fn name_profile(&self) -> FsProfile {
        PROFILE
    }

    fn is_cloud_managed(&self, path: &Path) -> Result<bool, FsError> {
        cloud::is_in_sync_root(path)
    }

    fn open_for_read(&self, dir: &WindowsDir, name: &str) -> Result<WindowsSource, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        let parent = open_dirs(dir, &rel.parent(), SHARE_ALL)?;
        let found = open_at(parent.as_handle(), rel.leaf(), inspect())?;
        let info = nt::info(found.as_handle())?;
        if info.is_link() {
            return Err(FsError::EscapesRoot);
        }
        if info.is_placeholder() {
            return Err(FsError::Placeholder);
        }
        if info.kind() != EntryKind::File {
            return Err(FsError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a regular file",
            )));
        }
        // The same object again, not the name again: what was checked above is what is read.
        let readable = open_at(
            found.as_handle(),
            "",
            Opening {
                access: FILE_GENERIC_READ,
                share: SHARE_ALL,
                create_new: false,
                options: FILE_NON_DIRECTORY_FILE,
            },
        )?;
        Ok(WindowsSource::new(File::from(readable)))
    }

    fn walk(&self, dir: &WindowsDir) -> Result<DirListing, FsError> {
        // A handle of its own: the listing position lives in the handle, and `dir` may be shared.
        let own = open_at(
            dir.handle.as_handle(),
            "",
            Opening::existing(DIR_ACCESS, SHARE_ALL),
        )?;
        let mut listing = DirListing::default();
        for entry in nt::list(own.as_handle())? {
            match entry.name {
                Some(name) => listing.entries.push(DirEntry {
                    name,
                    stat: entry.info.stat(),
                }),
                None => listing.unrepresentable += 1,
            }
        }
        Ok(listing)
    }
}

fn inspect() -> Opening {
    Opening::existing(INSPECT_ACCESS, SHARE_ALL)
}

/// Opens what the name is, to rename or remove it.
fn removable() -> Opening {
    Opening::existing(DELETE | INSPECT_ACCESS, SHARE_ALL)
}

/// An exclusive create; the handle may rename and delete its file.
fn new_file() -> Opening {
    Opening {
        access: FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE,
        share: FILE_SHARE_READ | FILE_SHARE_DELETE,
        create_new: true,
        options: FILE_NON_DIRECTORY_FILE,
    }
}

fn inspect_name(dir: &WindowsDir, name: &str) -> Result<Info, FsError> {
    let rel = RelPath::parse(name, PROFILE)?;
    let parent = open_dirs(dir, &rel.parent(), SHARE_ALL)?;
    nt::info(open_at(parent.as_handle(), rel.leaf(), inspect())?.as_handle())
}

/// A handle for the directory `path` beneath `dir`; an empty path is `dir` itself.
fn open_dirs(
    dir: &WindowsDir,
    path: &RelPath,
    share: FILE_SHARE_MODE,
) -> Result<OwnedHandle, FsError> {
    let mut held: Option<OwnedHandle> = None;
    for part in path.components() {
        let from = held
            .as_ref()
            .map_or(dir.handle.as_handle(), |h| h.as_handle());
        held = Some(open_component(from, part, share)?);
    }
    match held {
        Some(handle) => Ok(handle),
        None => Ok(dir.handle.try_clone()?),
    }
}

fn open_component(
    dir: BorrowedHandle<'_>,
    name: &str,
    share: FILE_SHARE_MODE,
) -> Result<OwnedHandle, FsError> {
    let handle = open_at(dir, name, Opening::existing(DIR_ACCESS, share))?;
    let info = nt::info(handle.as_handle())?;
    if info.is_link() {
        return Err(FsError::EscapesRoot);
    }
    require_dir(&info)?;
    Ok(handle)
}

fn require_dir(info: &Info) -> Result<(), FsError> {
    if info.is_dir() {
        Ok(())
    } else {
        Err(FsError::Io(io::ErrorKind::NotADirectory.into()))
    }
}

fn is_held(dir: BorrowedHandle<'_>, name: &str) -> bool {
    matches!(open_at(dir, name, removable()), Err(FsError::Locked))
}

fn random_hex() -> String {
    Uuid::new_v4().simple().to_string()
}
