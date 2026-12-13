//! The Finder trash, reached by renaming: `~/.Trash` for the volume of the home folder, `<volume>/.Trashes/<uid>`
//! for another one. The system's trash call takes only a path, and a folder of that path could be swapped for a
//! link while it runs. Here the source is a name beneath the handle of its folder, so only the trash is a path.
//! Finder's "Put Back" does not know such an item. A background program may move into `~/.Trash` but not open it.

use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, CWD, FileType, Mode, RawMode, Stat, chmod, fstatfs, lstat, mkdir, statat,
};
use rustix::io::Errno;
use rustix::process::geteuid;

use super::super::{FsError, RelPath};
use super::resolve::{Resolver, map_errno};
use super::{UnixDir, macos, rename};

const MAX_NAME_ATTEMPTS: u32 = 1000;
const MAX_NAME_BYTES: usize = 240;

pub(super) fn trash(
    resolver: &Resolver,
    home: Option<&Path>,
    dir: &UnixDir,
    rel: &RelPath,
) -> Result<(), FsError> {
    let parent = resolver.open_parent(dir.fd.as_fd(), rel)?;
    let leaf = rel.leaf();
    let found = statat(&parent, leaf, AtFlags::SYMLINK_NOFOLLOW).map_err(map_errno)?;
    if macos::is_dataless(&found) {
        return Err(FsError::Placeholder);
    }
    let trash = trash_folder(&parent, &found, home)?;
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let target = trash.join(numbered(leaf, attempt));
        let target = target.to_str().ok_or(FsError::TrashUnavailable)?;
        match rename::rename_new(parent.as_fd(), leaf, CWD, target) {
            Ok(()) => return Ok(()),
            Err(FsError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(FsError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {
                return Err(FsError::Io(e));
            }
            Err(e) => {
                tracing::warn!(error = %e, "the trash does not take the file");
                return Err(FsError::TrashUnavailable);
            }
        }
    }
    Err(FsError::TrashUnavailable)
}

/// The trash on the volume of `found`. A folder that is a link or somebody else's is not one.
fn trash_folder(parent: &OwnedFd, found: &Stat, home: Option<&Path>) -> Result<PathBuf, FsError> {
    if let Some(home) = home {
        let trash = home.join(".Trash");
        if is_own_folder(&trash, found.st_dev) {
            return Ok(trash);
        }
    }
    let volume = fstatfs(parent).map_err(map_errno)?;
    let mount: Vec<u8> = volume
        .f_mntonname
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| c.cast_unsigned())
        .collect();
    let mount = PathBuf::from(String::from_utf8(mount).map_err(|_| FsError::TrashUnavailable)?);
    let shared = mount.join(".Trashes");
    make(&shared, 0o1333)?;
    if !lstat(&shared).is_ok_and(|st| FileType::from_raw_mode(st.st_mode) == FileType::Directory) {
        return Err(FsError::TrashUnavailable);
    }
    let own = shared.join(geteuid().as_raw().to_string());
    make(&own, 0o700)?;
    if is_own_folder(&own, found.st_dev) {
        Ok(own)
    } else {
        Err(FsError::TrashUnavailable)
    }
}

/// Makes `folder` when it is not there, with exactly `mode`: `mkdir` alone would take bits away, and others on
/// the computer make their own folder in the shared one.
fn make(folder: &Path, mode: RawMode) -> Result<(), FsError> {
    let mode = Mode::from_raw_mode(mode);
    let made = match mkdir(folder, mode) {
        Ok(()) => chmod(folder, mode),
        Err(Errno::EXIST) => Ok(()),
        Err(error) => Err(error),
    };
    made.map_err(|error| {
        tracing::warn!(%error, "no trash can be made on the volume");
        FsError::TrashUnavailable
    })
}

fn is_own_folder(path: &Path, volume: i32) -> bool {
    lstat(path).is_ok_and(|st| {
        FileType::from_raw_mode(st.st_mode) == FileType::Directory
            && st.st_uid == geteuid().as_raw()
            && st.st_dev == volume
    })
}

/// `name`, then `name 2`, `name 3` with the extension kept, within the length a file name may have.
fn numbered(name: &str, attempt: u32) -> String {
    let dot = name.rfind('.').filter(|at| *at > 0);
    let (stem, extension) = name.split_at(dot.unwrap_or(name.len()));
    let number = if attempt == 1 {
        String::new()
    } else {
        format!(" {attempt}")
    };
    let room = MAX_NAME_BYTES.saturating_sub(number.len() + extension.len());
    let mut end = room.min(stem.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let stem = &stem[..end];
    format!("{stem}{number}{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_a_number_before_its_extension_and_stays_short_enough() {
        // Arrange
        let long = format!("{}.txt", "é".repeat(200));

        // Act
        let names = [
            numbered("a.tar.gz", 1),
            numbered("a.tar.gz", 2),
            numbered(".hidden", 3),
        ];
        let cut = numbered(&long, 12);

        // Assert
        assert_eq!(names, ["a.tar.gz", "a.tar 2.gz", ".hidden 3"]);
        assert!(
            cut.len() <= MAX_NAME_BYTES && cut.ends_with(" 12.txt"),
            "{cut}"
        );
    }
}
