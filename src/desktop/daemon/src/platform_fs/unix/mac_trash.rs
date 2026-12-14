//! The Finder trash, reached by renaming: `~/.Trash` for the volume of the home folder, `<volume>/.Trashes/<uid>`
//! for another one. The system's trash call takes only a path, and a folder of that path could be swapped for a
//! link while it runs. Here the source is a name beneath the handle of its folder. So is the target on a shared
//! volume: whoever made `.Trashes` there may rename what is in it (D46). `~/.Trash` stays a path: a background
//! program may move into it but not open it, and only this user can put something else in its place.
//! Finder's "Put Back" does not know such an item.

use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, CWD, FileType, Mode, OFlags, RawMode, Stat, chmodat, fstat, fstatfs, lstat, mkdir,
    open, statat,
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
    move_into(parent.as_fd(), leaf, &trash)
}

/// The trash a file goes to.
enum Trash {
    Home(PathBuf),
    /// The user's folder in the shared trash of a volume, held open.
    Volume(OwnedFd),
}

fn move_into(parent: BorrowedFd<'_>, leaf: &str, trash: &Trash) -> Result<(), FsError> {
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let name = numbered(leaf, attempt);
        let moved = match trash {
            Trash::Home(folder) => {
                let target = folder.join(name);
                let target = target.to_str().ok_or(FsError::TrashUnavailable)?;
                rename::rename_new(parent, leaf, CWD, target)
            }
            Trash::Volume(folder) => rename::rename_new(parent, leaf, folder.as_fd(), &name),
        };
        match moved {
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
fn trash_folder(parent: &OwnedFd, found: &Stat, home: Option<&Path>) -> Result<Trash, FsError> {
    if let Some(home) = home {
        let trash = home.join(".Trash");
        if is_own_folder(&trash, found.st_dev) {
            return Ok(Trash::Home(trash));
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
    volume_trash(&mount, found.st_dev).map(Trash::Volume)
}

/// The user's folder in the shared trash of the volume mounted at `mount`, made when it is not there.
fn volume_trash(mount: &Path, volume: i32) -> Result<OwnedFd, FsError> {
    let shared = mount.join(".Trashes");
    make(&shared, 0o1333)?;
    let own = shared.join(geteuid().as_raw().to_string());
    make(&own, 0o700)?;
    // Neither `.Trashes` nor the folder in it may be a link; the handle then stays the folder that was checked.
    let no_links = OFlags::from_bits_retain(libc::O_NOFOLLOW_ANY.cast_unsigned());
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | no_links;
    let folder = open(&own, flags, Mode::empty()).map_err(|error| {
        tracing::warn!(%error, "the trash of the volume cannot be opened");
        FsError::TrashUnavailable
    })?;
    let st = fstat(&folder).map_err(map_errno)?;
    if st.st_uid == geteuid().as_raw() && st.st_dev == volume {
        Ok(folder)
    } else {
        Err(FsError::TrashUnavailable)
    }
}

/// Makes `folder` when it is not there, with exactly `mode`: `mkdir` alone would take bits away, and others on
/// the computer make their own folder in the shared one.
fn make(folder: &Path, mode: RawMode) -> Result<(), FsError> {
    let mode = Mode::from_raw_mode(mode);
    let made = match mkdir(folder, mode) {
        Ok(()) => chmodat(CWD, folder, mode, AtFlags::SYMLINK_NOFOLLOW),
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
    use std::fs;
    use std::os::unix::fs::{MetadataExt, symlink};

    use super::*;

    /// A plain folder stands for the root of a volume; its path has no link in it, like a mount point.
    fn volume() -> (tempfile::TempDir, PathBuf, i32) {
        let dir = tempfile::tempdir().expect("volume");
        let root = dir.path().canonicalize().expect("canonical");
        let device = i32::try_from(fs::metadata(&root).expect("meta").dev()).expect("device");
        (dir, root, device)
    }

    #[test]
    fn a_volume_trash_swapped_for_a_link_after_the_check_still_takes_the_file() {
        // Arrange
        let (_dir, root, device) = volume();
        fs::write(root.join("doomed"), b"precious").expect("file");
        fs::create_dir(root.join("elsewhere")).expect("elsewhere");
        let trash = Trash::Volume(volume_trash(&root, device).expect("trash"));
        let own = root.join(".Trashes").join(geteuid().as_raw().to_string());
        fs::rename(&own, root.join("kept")).expect("moved away");
        symlink(root.join("elsewhere"), &own).expect("link");
        let parent = fs::File::open(&root).expect("parent");

        // Act
        move_into(parent.as_fd(), "doomed", &trash).expect("moved");

        // Assert
        assert_eq!(
            fs::read(root.join("kept/doomed")).expect("file"),
            b"precious"
        );
        assert!(!root.join("elsewhere/doomed").exists());
    }

    #[test]
    fn a_volume_trash_that_is_a_link_is_no_trash() {
        for linked in [".Trashes", "own"] {
            // Arrange
            let (_dir, root, device) = volume();
            let uid = geteuid().as_raw().to_string();
            fs::create_dir_all(root.join("elsewhere").join(&uid)).expect("elsewhere");
            if linked == "own" {
                fs::create_dir(root.join(".Trashes")).expect("shared");
                symlink(root.join("elsewhere"), root.join(".Trashes").join(&uid)).expect("link");
            } else {
                symlink(root.join("elsewhere"), root.join(".Trashes")).expect("link");
            }

            // Act
            let trash = volume_trash(&root, device);

            // Assert
            assert!(matches!(trash, Err(FsError::TrashUnavailable)), "{linked}");
        }
    }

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
