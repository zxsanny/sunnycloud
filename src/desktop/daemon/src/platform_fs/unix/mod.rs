//! Linux and macOS [`PlatformFs`]: handle-relative system calls only (see `resolve`). The trash differs: the
//! freedesktop one on Linux (see `trash`), the Finder one on macOS (see `mac_trash`). What else macOS does
//! differently is in `macos`.

#[cfg(target_os = "linux")]
mod local_time;
#[cfg(target_os = "macos")]
mod mac_trash;
#[cfg(target_os = "macos")]
mod macos;
mod rename;
mod resolve;
mod source;
#[cfg(target_os = "linux")]
mod trash;

use std::fs::File;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::time::SystemTime;

use rustix::fs::{
    AtFlags, CWD, FileType, Mode, OFlags, RawMode, Stat, mkdirat, renameat, statat, unlinkat,
};
use sc_names::FsProfile;
use uuid::Uuid;

use self::resolve::{Resolver, map_errno};
pub use self::source::{UnixSource, UnixTemp};
use super::{
    DirEntry, DirListing, EntryKind, FileId, FileStat, FsError, PlatformFs, RelPath, TEMP_PREFIX,
    require_temp,
};

#[cfg(target_os = "linux")]
const PROFILE: FsProfile = FsProfile::PosixCaseSensitive;
#[cfg(target_os = "macos")]
const PROFILE: FsProfile = FsProfile::CaseInsensitivePreserving;
const FILE_MODE: RawMode = 0o666;
const DIR_MODE: RawMode = 0o777;
/// NFS, SMB, CIFS and SMB2 super block magics (`linux/magic.h`).
#[cfg(target_os = "linux")]
const NETWORK_FILE_SYSTEMS: [u32; 4] = [0x6969, 0x517B, 0xFF53_4D42, 0xFE53_4D42];
const PROBE_PREFIX: &str = "sc-probe-";
const NAME_ATTEMPTS: u32 = 8;

/// A directory handle plus the path it was reached by, kept only to write `Path=` in `.trashinfo`.
#[derive(Debug)]
pub struct UnixDir {
    fd: OwnedFd,
    path: PathBuf,
}

#[derive(Debug)]
pub struct UnixFs {
    resolver: Resolver,
    #[cfg(target_os = "linux")]
    data_home: Option<PathBuf>,
    #[cfg(target_os = "macos")]
    home: Option<PathBuf>,
}

impl Default for UnixFs {
    fn default() -> Self {
        Self::new()
    }
}

impl UnixFs {
    /// Uses `openat2` when the kernel (and its sandbox) allows it, otherwise per-component `O_NOFOLLOW`.
    /// On Linux the home trash is `$XDG_DATA_HOME/Trash`, or `$HOME/.local/share/Trash`. On macOS the process
    /// is told never to download an evicted file.
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        macos::never_download();
        Self {
            resolver: Resolver::detect(),
            #[cfg(target_os = "linux")]
            data_home: data_home_from_env(),
            #[cfg(target_os = "macos")]
            home: home_from_env(),
        }
    }

    /// Forces the per-component fallback used on kernels without `openat2`.
    pub fn without_openat2(mut self) -> Self {
        self.resolver = Resolver::component_walk();
        self
    }

    /// The home folder whose `.Trash` takes what is deleted on its volume.
    #[cfg(target_os = "macos")]
    pub fn with_home(mut self, home: PathBuf) -> Self {
        self.home = Some(home);
        self
    }

    #[cfg(target_os = "linux")]
    pub fn with_data_home(mut self, data_home: PathBuf) -> Self {
        self.data_home = Some(data_home);
        self
    }

    pub fn uses_openat2(&self) -> bool {
        self.resolver.uses_openat2()
    }
}

#[cfg(target_os = "linux")]
fn data_home_from_env() -> Option<PathBuf> {
    let absolute = |v: std::ffi::OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    std::env::var_os("XDG_DATA_HOME")
        .and_then(absolute)
        .or_else(|| {
            std::env::var_os("HOME")
                .and_then(absolute)
                .map(|home| home.join(".local/share"))
        })
}

#[cfg(target_os = "macos")]
fn home_from_env() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

impl PlatformFs for UnixFs {
    type Dir = UnixDir;
    type Temp = UnixTemp;
    type Source = UnixSource;

    fn open_root(&self, path: &Path) -> Result<UnixDir, FsError> {
        let path = path.canonicalize()?;
        let fd = rustix::fs::openat(
            CWD,
            &path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(map_errno)?;
        Ok(UnixDir { fd, path })
    }

    fn open_dir(&self, dir: &UnixDir, name: &str) -> Result<UnixDir, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        let fd = self.resolver.open(
            dir.fd.as_fd(),
            &rel,
            OFlags::RDONLY | OFlags::DIRECTORY,
            Mode::empty(),
        )?;
        Ok(UnixDir {
            fd,
            path: dir.path.join(rel.as_string()),
        })
    }

    #[cfg(target_os = "linux")]
    fn is_network(&self, root: &UnixDir) -> Result<bool, FsError> {
        let kind = rustix::fs::fstatfs(&root.fd).map_err(map_errno)?.f_type;
        // The field is signed and 32 bits wide on some targets.
        Ok(NETWORK_FILE_SYSTEMS.contains(&(kind as u32)))
    }

    #[cfg(target_os = "macos")]
    fn is_network(&self, root: &UnixDir) -> Result<bool, FsError> {
        let flags = rustix::fs::fstatfs(&root.fd).map_err(map_errno)?.f_flags;
        Ok(!macos::is_local(flags))
    }

    fn is_case_insensitive(&self, root: &UnixDir) -> Result<bool, FsError> {
        let lower = format!("{PROBE_PREFIX}{}", random_hex());
        let upper = RelPath::parse(&lower.to_uppercase(), PROFILE)?;
        let lower = RelPath::parse(&lower, PROFILE)?;
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL;
        self.resolver.open(
            root.fd.as_fd(),
            &lower,
            flags,
            Mode::from_raw_mode(FILE_MODE),
        )?;
        let found = match self
            .resolver
            .open(root.fd.as_fd(), &upper, OFlags::RDONLY, Mode::empty())
        {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        };
        unlinkat(root.fd.as_fd(), lower.leaf(), AtFlags::empty()).map_err(map_errno)?;
        found
    }

    fn create_new_in(&self, dir: &UnixDir, name: &str) -> Result<UnixTemp, FsError> {
        let target_dir = RelPath::parse(name, PROFILE)?.parent();
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL;
        for _ in 0..NAME_ATTEMPTS {
            let temp_name = format!("{TEMP_PREFIX}{}", random_hex());
            let path = target_dir.join(&temp_name);
            match self
                .resolver
                .open(dir.fd.as_fd(), &path, flags, Mode::from_raw_mode(FILE_MODE))
            {
                Ok(fd) => {
                    return Ok(UnixTemp {
                        file: File::from(fd),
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

    fn rename_over_in(&self, dir: &UnixDir, temp: UnixTemp, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        if rel.parent() != temp.dir {
            return Err(FsError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the target is not in the temp file's directory",
            )));
        }
        temp.file.sync_all()?;
        let parent = self.resolver.open_parent(dir.fd.as_fd(), &rel)?;
        renameat(&parent, temp.name.as_str(), &parent, rel.leaf()).map_err(map_errno)
    }

    fn discard_temp(&self, dir: &UnixDir, temp: UnixTemp) -> Result<(), FsError> {
        let path = temp.dir.join(&temp.name);
        let parent = self.resolver.open_parent(dir.fd.as_fd(), &path)?;
        unlinkat(&parent, temp.name.as_str(), AtFlags::empty()).map_err(map_errno)
    }

    fn remove_stale_temp(&self, dir: &UnixDir, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        require_temp(&rel)?;
        let parent = self.resolver.open_parent(dir.fd.as_fd(), &rel)?;
        unlinkat(&parent, rel.leaf(), AtFlags::empty()).map_err(map_errno)
    }

    fn create_dir(&self, dir: &UnixDir, name: &str) -> Result<FileStat, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        let parent = self.resolver.open_parent(dir.fd.as_fd(), &rel)?;
        mkdirat(&parent, rel.leaf(), Mode::from_raw_mode(DIR_MODE)).map_err(map_errno)?;
        let stat = statat(&parent, rel.leaf(), AtFlags::SYMLINK_NOFOLLOW).map_err(map_errno)?;
        Ok(file_stat(&stat))
    }

    fn rename_new(&self, dir: &UnixDir, from: &str, to: &str) -> Result<(), FsError> {
        let (from, to) = (RelPath::parse(from, PROFILE)?, RelPath::parse(to, PROFILE)?);
        let old = self.resolver.open_parent(dir.fd.as_fd(), &from)?;
        let new = self.resolver.open_parent(dir.fd.as_fd(), &to)?;
        rename::rename_new(old.as_fd(), from.leaf(), new.as_fd(), to.leaf())
    }

    #[cfg(target_os = "linux")]
    fn trash(&self, dir: &UnixDir, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        trash::trash(
            &self.resolver,
            self.data_home.as_deref(),
            SystemTime::now(),
            dir,
            &rel,
        )
    }

    #[cfg(target_os = "macos")]
    fn trash(&self, dir: &UnixDir, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        mac_trash::trash(&self.resolver, self.home.as_deref(), dir, &rel)
    }

    fn stat_no_follow(&self, dir: &UnixDir, name: &str) -> Result<FileStat, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        let parent = self.resolver.open_parent(dir.fd.as_fd(), &rel)?;
        let stat = statat(&parent, rel.leaf(), AtFlags::SYMLINK_NOFOLLOW).map_err(map_errno)?;
        Ok(file_stat(&stat))
    }

    fn name_profile(&self) -> FsProfile {
        PROFILE
    }

    /// Linux has no cloud files of the system.
    #[cfg(target_os = "linux")]
    fn is_cloud_managed(&self, _path: &Path) -> Result<bool, FsError> {
        Ok(false)
    }

    #[cfg(target_os = "macos")]
    fn is_cloud_managed(&self, path: &Path) -> Result<bool, FsError> {
        Ok(macos::is_cloud_folder(
            &path.canonicalize()?,
            self.home.as_deref(),
        ))
    }

    fn open_for_read(&self, dir: &UnixDir, name: &str) -> Result<UnixSource, FsError> {
        let rel = RelPath::parse(name, PROFILE)?;
        // NONBLOCK keeps the open of a FIFO from hanging; the type check below then refuses it.
        let fd = self.resolver.open(
            dir.fd.as_fd(),
            &rel,
            OFlags::RDONLY | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        let file = File::from(fd);
        // Opening an evicted file downloads nothing; reading it would.
        #[cfg(target_os = "macos")]
        if macos::is_dataless(&rustix::fs::fstat(&file).map_err(map_errno)?) {
            return Err(FsError::Placeholder);
        }
        if !file.metadata()?.is_file() {
            return Err(FsError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a regular file",
            )));
        }
        Ok(UnixSource::new(file))
    }

    fn walk(&self, dir: &UnixDir) -> Result<DirListing, FsError> {
        let mut reader = rustix::fs::Dir::read_from(&dir.fd).map_err(map_errno)?;
        let mut listing = DirListing::default();
        while let Some(entry) = reader.read() {
            let entry = entry.map_err(map_errno)?;
            let raw = entry.file_name();
            if matches!(raw.to_bytes(), b"." | b"..") {
                continue;
            }
            let Ok(name) = std::str::from_utf8(raw.to_bytes()) else {
                listing.unrepresentable += 1;
                continue;
            };
            match statat(&dir.fd, raw, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => listing.entries.push(DirEntry {
                    name: name.to_owned(),
                    stat: file_stat(&stat),
                }),
                // Removed between listing and stat: it is gone, not a failure of the walk.
                Err(rustix::io::Errno::NOENT) => {}
                Err(e) => return Err(map_errno(e)),
            }
        }
        Ok(listing)
    }
}

fn file_stat(st: &Stat) -> FileStat {
    let kind = match FileType::from_raw_mode(st.st_mode) {
        FileType::RegularFile => EntryKind::File,
        FileType::Directory => EntryKind::Dir,
        FileType::Symlink => EntryKind::Symlink,
        FileType::Fifo => EntryKind::Fifo,
        FileType::Socket => EntryKind::Socket,
        FileType::BlockDevice | FileType::CharacterDevice => EntryKind::Device,
        FileType::Unknown => EntryKind::Other,
    };
    #[cfg(target_os = "macos")]
    let kind = if macos::is_dataless(st) && matches!(kind, EntryKind::File | EntryKind::Dir) {
        EntryKind::Placeholder
    } else {
        kind
    };
    FileStat {
        kind,
        size: st.st_size.unsigned_abs(),
        mtime_ns: st
            .st_mtime
            .saturating_mul(1_000_000_000)
            .saturating_add(i64::from(st.st_mtime_nsec as i32)),
        id: FileId {
            volume: volume(st),
            index: st.st_ino,
        },
    }
}

#[cfg(target_os = "linux")]
fn volume(st: &Stat) -> u64 {
    st.st_dev
}

#[cfg(target_os = "macos")]
fn volume(st: &Stat) -> u64 {
    u64::from(st.st_dev.cast_unsigned())
}

/// 16 hex digits of a fresh random number.
fn random_hex() -> String {
    Uuid::new_v4().simple().to_string().split_off(16)
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
