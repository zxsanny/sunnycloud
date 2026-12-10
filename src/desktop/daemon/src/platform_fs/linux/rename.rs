use std::io;
use std::os::fd::BorrowedFd;

use rustix::fs::{
    AtFlags, FileType, RenameFlags, linkat, renameat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;

use super::super::FsError;
use super::resolve::map_errno;

/// Renames without ever replacing what is at the new name.
pub(super) fn rename_new(
    old_dir: BorrowedFd<'_>,
    old: &str,
    new_dir: BorrowedFd<'_>,
    new: &str,
) -> Result<(), FsError> {
    match renameat_with(old_dir, old, new_dir, new, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        // NFS and some FUSE file systems do not know the flag.
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {
            rename_without_flag(old_dir, old, new_dir, new)
        }
        // A case-insensitive directory finds the file itself under the new spelling.
        Err(Errno::EXIST) if is_other_spelling(old_dir, old, new_dir, new)? => {
            renameat(old_dir, old, new_dir, new).map_err(failure)
        }
        Err(e) => Err(failure(e)),
    }
}

fn rename_without_flag(
    old_dir: BorrowedFd<'_>,
    old: &str,
    new_dir: BorrowedFd<'_>,
    new: &str,
) -> Result<(), FsError> {
    let stat = statat(old_dir, old, AtFlags::SYMLINK_NOFOLLOW).map_err(map_errno)?;
    if FileType::from_raw_mode(stat.st_mode) == FileType::Directory {
        // A directory replaces nothing but an empty directory.
        return renameat(old_dir, old, new_dir, new).map_err(failure);
    }
    linkat(old_dir, old, new_dir, new, AtFlags::empty()).map_err(failure)?;
    unlinkat(old_dir, old, AtFlags::empty()).map_err(map_errno)
}

fn is_other_spelling(
    old_dir: BorrowedFd<'_>,
    old: &str,
    new_dir: BorrowedFd<'_>,
    new: &str,
) -> Result<bool, FsError> {
    if old == new || old.to_lowercase() != new.to_lowercase() {
        return Ok(false);
    }
    let id = |dir, name| {
        statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)
            .map(|stat| (stat.st_dev, stat.st_ino))
            .map_err(map_errno)
    };
    Ok(id(old_dir, old)? == id(new_dir, new)?)
}

/// Here `EXDEV` is a mount point inside the root, not a way out of it.
fn failure(e: Errno) -> FsError {
    match e {
        Errno::XDEV => FsError::Io(io::ErrorKind::CrossesDevices.into()),
        Errno::NOTEMPTY | Errno::ISDIR | Errno::NOTDIR => {
            FsError::Io(io::ErrorKind::AlreadyExists.into())
        }
        other => map_errno(other),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::os::fd::AsFd;

    use super::*;

    #[test]
    fn the_fallback_moves_files_and_folders_and_replaces_nothing() {
        // Arrange
        let tmp = tempfile::tempdir().expect("temp dir");
        let at = |name: &str| tmp.path().join(name);
        fs::write(at("a"), b"a").expect("a");
        fs::write(at("taken"), b"taken").expect("taken");
        fs::create_dir(at("d")).expect("d");
        fs::create_dir(at("full")).expect("full");
        fs::write(at("full/x"), b"x").expect("x");
        let dir = File::open(tmp.path()).expect("dir");
        let rename = |old, new| rename_without_flag(dir.as_fd(), old, dir.as_fd(), new);

        // Act
        let refused = [
            rename("a", "taken"),
            rename("d", "taken"),
            rename("d", "full"),
        ];
        rename("a", "b").expect("file");
        rename("d", "e").expect("folder");

        // Assert
        for result in refused {
            assert!(
                matches!(&result, Err(FsError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists),
                "{result:?}"
            );
        }
        assert_eq!(fs::read(at("taken")).expect("taken"), b"taken");
        assert_eq!(fs::read(at("b")).expect("b"), b"a");
        assert!(at("e").is_dir() && !at("a").exists() && !at("d").exists());
    }
}
