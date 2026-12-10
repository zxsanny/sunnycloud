//! A delete that cannot lose a file. The shell destroys an item that is too large for the recycle bin, says
//! beforehand that it will recycle it and only afterwards that it did not. So a file gets a second name
//! ([`Spare`]) before the shell sees it, and gets its own name back when the shell destroyed the first one.

use std::io;
use std::os::windows::io::{AsHandle, BorrowedHandle, OwnedHandle};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::DELETE;

use super::super::{FsError, RelPath, TEMP_PREFIX};
use super::nt::{self, DIR_ACCESS, INSPECT_ACCESS, Opening, SHARE_ALL, SHARE_PINNED, open_at};
use super::recycle::{Fate, recycle};
use super::{WindowsDir, inspect, open_component, random_hex};

pub(super) fn trash(dir: &WindowsDir, rel: &RelPath) -> Result<(), FsError> {
    // The shell takes a path, so every directory on it is held until the shell is done: none can be
    // renamed away or swapped for a junction in the meantime.
    let mut held = vec![open_at(
        dir.handle.as_handle(),
        "",
        Opening::existing(DIR_ACCESS, SHARE_PINNED),
    )?];
    for part in rel.parent().components() {
        let next = open_component(last(&held, dir), part, SHARE_PINNED)?;
        held.push(next);
    }
    let parent = last(&held, dir);
    let leaf = rel.leaf();

    let found = nt::info(open_at(parent, leaf, inspect())?.as_handle())?;
    if found.is_placeholder() {
        return Err(FsError::Placeholder);
    }
    let path = shell_path(&nt::final_path(parent)?.join(leaf)).ok_or(FsError::TrashUnavailable)?;
    if !found.is_dir() {
        let spare = Spare::new(parent, leaf)?;
        return spare.settle(parent, leaf, recycle(&path));
    }
    // A directory can have no second name, so its content must be gone before it.
    if !found.is_link() {
        let content = open_at(parent, leaf, Opening::existing(DIR_ACCESS, SHARE_ALL))?;
        if !nt::list(content.as_handle())?.is_empty() {
            return Err(FsError::Io(io::ErrorKind::DirectoryNotEmpty.into()));
        }
    }
    recycle(&path).map(drop)
}

/// A hard link to the file, next to it, under a temp name.
struct Spare {
    link: OwnedHandle,
    index: u64,
}

impl Spare {
    /// `Locked` when another program would not let the file go.
    fn new(parent: BorrowedHandle<'_>, leaf: &str) -> Result<Self, FsError> {
        let removable = Opening::existing(DELETE | INSPECT_ACCESS, SHARE_ALL);
        let file = open_at(parent, leaf, removable)?;
        let name = format!("{TEMP_PREFIX}{}", random_hex());
        nt::link(file.as_handle(), parent, &name).map_err(no_second_name)?;
        // Opened by its own name: deleting or renaming through a handle acts on the name it was opened by.
        let link = open_at(parent, &name, removable)?;
        let index = nt::info(link.as_handle())?.index;
        Ok(Self { link, index })
    }

    fn settle(
        self,
        parent: BorrowedHandle<'_>,
        leaf: &str,
        fate: Result<Fate, FsError>,
    ) -> Result<(), FsError> {
        let link = self.link.as_handle();
        if matches!(fate, Ok(Fate::Recycled)) {
            return nt::delete(link);
        }
        let in_place = open_at(parent, leaf, inspect())
            .and_then(|h| nt::info(h.as_handle()))
            .is_ok_and(|info| info.index == self.index);
        if in_place {
            nt::delete(link)?;
        } else {
            nt::rename(link, parent, leaf, nt::Existing::Keep)?;
        }
        Err(fate.err().unwrap_or(FsError::TrashUnavailable))
    }
}

/// A file at its link limit: without a second name nothing guarantees that the shell keeps the file.
fn no_second_name(e: FsError) -> FsError {
    match e {
        FsError::Io(e) if e.kind() == io::ErrorKind::TooManyLinks => FsError::TrashUnavailable,
        other => other,
    }
}

fn last<'a>(held: &'a [OwnedHandle], dir: &'a WindowsDir) -> BorrowedHandle<'a> {
    held.last().unwrap_or(&dir.handle).as_handle()
}

/// The shell does not parse the `\\?\` form. `None` for a network share, which has no recycle bin, and for a
/// volume without a drive letter.
fn shell_path(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?.strip_prefix(r"\\?\")?;
    text.as_bytes()
        .get(1)
        .is_some_and(|b| *b == b':')
        .then(|| PathBuf::from(text))
}
