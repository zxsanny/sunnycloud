//! In-memory [`PlatformFs`] for unit tests of the modules that sit on top of it (applier, merger, uploads).
//! One `FakeFs` is one tree; `Clone` shares it. It checks names with the same rules as the real
//! implementations, and lets a test make the trash unavailable, lock a file or mark a placeholder.

mod files;
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use sc_names::FsProfile;

use super::{
    DirEntry, DirListing, EntryKind, FileId, FileStat, FsError, PlatformFs, RelPath, TEMP_PREFIX,
    require_temp,
};

use files::{FakeSource, FakeTemp};

#[derive(Default)]
struct State {
    files: BTreeMap<String, FakeFile>,
    /// Path to file id.
    dirs: BTreeMap<String, u64>,
    trashed: Vec<String>,
    locked: BTreeSet<String>,
    /// Every `open_for_read`, also a refused one.
    opened: Vec<String>,
    trash_unavailable: bool,
    case_insensitive: bool,
    network: bool,
    root_refused: bool,
    read_only: bool,
    next_id: u64,
    before_rename: Option<Hook>,
}

type Hook = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone)]
struct FakeFile {
    id: u64,
    data: Vec<u8>,
    mtime_ns: i64,
    kind: EntryKind,
}

#[derive(Clone, Default)]
pub struct FakeFs {
    state: Arc<Mutex<State>>,
}

/// A directory of the fake tree: its path from the root (empty for the root).
#[derive(Clone, Debug)]
pub struct FakeDir(String);

impl State {
    /// The spelling under which `path` is stored.
    fn spelled(&self, path: String) -> String {
        if !self.case_insensitive {
            return path;
        }
        let wanted = path.to_lowercase();
        let mut stored = self.files.keys().chain(self.dirs.keys());
        match stored.find(|stored| stored.to_lowercase() == wanted) {
            Some(stored) => stored.clone(),
            None => path,
        }
    }

    fn is_taken(&self, path: &str) -> bool {
        let path = self.spelled(path.to_owned());
        self.files.contains_key(&path) || self.dirs.contains_key(&path)
    }
}

impl FakeFs {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("fake file system state poisoned")
    }

    pub fn add_dir(&self, path: &str) {
        let mut st = self.state();
        st.next_id += 1;
        let id = st.next_id;
        st.dirs.entry(path.to_owned()).or_insert(id);
    }

    pub fn add_file(&self, path: &str, data: &[u8]) {
        let mut st = self.state();
        st.next_id += 1;
        let id = st.next_id;
        st.files.insert(
            path.to_owned(),
            FakeFile {
                id,
                data: data.to_vec(),
                mtime_ns: 0,
                kind: EntryKind::File,
            },
        );
    }

    /// Replaces the content and sets the modification time (what a user edit does).
    pub fn edit_file(&self, path: &str, data: &[u8], mtime_ns: i64) {
        let mut st = self.state();
        let file = st.files.get_mut(path).expect("edit_file: no such file");
        file.data = data.to_vec();
        file.mtime_ns = mtime_ns;
    }

    pub fn remove(&self, path: &str) {
        let mut st = self.state();
        if st.files.remove(path).is_none() {
            st.dirs.remove(path).expect("remove: nothing there");
        }
    }

    /// Moves a file, or a folder with everything in it. All keep their ids. A file goes over whatever is at `to`
    /// (what `rename(2)` does).
    pub fn rename(&self, from: &str, to: &str) {
        let mut st = self.state();
        if let Some(file) = st.files.remove(from) {
            st.files.insert(to.to_owned(), file);
            return;
        }
        let id = st.dirs.remove(from).expect("rename: nothing there");
        let below = format!("{from}/");
        let moved = |path: &String| Some(format!("{to}/{}", path.strip_prefix(&below)?));
        let files: Vec<_> = st
            .files
            .iter()
            .filter_map(|(path, file)| Some((path.clone(), moved(path)?, file.clone())))
            .collect();
        let dirs: Vec<_> = st
            .dirs
            .iter()
            .filter_map(|(path, id)| Some((path.clone(), moved(path)?, *id)))
            .collect();
        for (old, new, file) in files {
            st.files.remove(&old);
            st.files.insert(new, file);
        }
        for (old, new, id) in dirs {
            st.dirs.remove(&old);
            st.dirs.insert(new, id);
        }
        st.dirs.insert(to.to_owned(), id);
    }

    /// What a file system without stable ids does to `path` and everything in it when they are renamed.
    pub fn forget_ids(&self, path: &str) {
        let mut guard = self.state();
        let st = &mut *guard;
        let below = format!("{path}/");
        let files = st.files.iter_mut().map(|(path, file)| (path, &mut file.id));
        for (found, id) in files.chain(st.dirs.iter_mut()) {
            if found == path || found.starts_with(&below) {
                st.next_id += 1;
                *id = st.next_id;
            }
        }
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.state().files.get(path).map(|f| f.data.clone())
    }

    /// Every file and folder there is.
    pub fn paths(&self) -> Vec<String> {
        let st = self.state();
        let mut paths: Vec<_> = st.files.keys().chain(st.dirs.keys()).cloned().collect();
        paths.sort();
        paths
    }

    /// Paths moved to the trash, in order.
    pub fn trashed(&self) -> Vec<String> {
        self.state().trashed.clone()
    }

    pub fn set_trash_unavailable(&self, unavailable: bool) {
        self.state().trash_unavailable = unavailable;
    }

    /// The system refuses the root, as the privacy controls of macOS do.
    pub fn set_root_refused(&self, refused: bool) {
        self.state().root_refused = refused;
    }

    pub fn set_case_insensitive(&self, case_insensitive: bool) {
        self.state().case_insensitive = case_insensitive;
    }

    pub fn lock_file(&self, path: &str) {
        self.state().locked.insert(path.to_owned());
    }

    pub fn unlock_file(&self, path: &str) {
        self.state().locked.remove(path);
    }

    /// Runs before the daemon gives a file the name it is called with; a panic there is a stop at that moment.
    pub fn before_rename(&self, hook: Option<Hook>) {
        self.state().before_rename = hook;
    }

    fn announce(&self, target: &str) {
        let hook = self.state().before_rename.clone();
        if let Some(hook) = hook {
            hook(target);
        }
    }

    /// Makes the file a placeholder, a link, a socket and so on, or a file again.
    pub fn hard_link(&self, from: &str, to: &str) {
        let mut st = self.state();
        let file = st.files.get(from).expect("file").clone();
        st.files.insert(to.to_owned(), file);
    }

    pub fn set_kind(&self, path: &str, kind: EntryKind) {
        let mut st = self.state();
        st.files.get_mut(path).expect("file").kind = kind;
    }

    pub fn opened(&self) -> Vec<String> {
        self.state().opened.clone()
    }

    fn resolve(dir: &FakeDir, rel: &RelPath) -> String {
        let mut parts: Vec<&str> = dir.0.split('/').filter(|p| !p.is_empty()).collect();
        parts.extend(rel.components().iter().map(String::as_str));
        parts.join("/")
    }

    fn require_dir(&self, path: &str) -> Result<(), FsError> {
        if path.is_empty() || self.state().dirs.contains_key(path) {
            Ok(())
        } else {
            Err(not_found())
        }
    }
}

fn not_found() -> FsError {
    FsError::Io(io::Error::from(io::ErrorKind::NotFound))
}

fn already_exists() -> FsError {
    FsError::Io(io::Error::from(io::ErrorKind::AlreadyExists))
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn dir_stat(id: u64) -> FileStat {
    FileStat {
        kind: EntryKind::Dir,
        size: 0,
        mtime_ns: 0,
        id: FileId {
            volume: 1,
            index: id,
        },
    }
}

fn stat_of(file: &FakeFile) -> FileStat {
    FileStat {
        kind: file.kind,
        size: file.data.len() as u64,
        mtime_ns: file.mtime_ns,
        id: FileId {
            volume: 1,
            index: file.id,
        },
    }
}

impl PlatformFs for FakeFs {
    type Dir = FakeDir;
    type Temp = FakeTemp;
    type Source = FakeSource;

    fn open_root(&self, _path: &Path) -> Result<FakeDir, FsError> {
        if self.state().root_refused {
            return Err(FsError::PermissionDenied);
        }
        Ok(FakeDir(String::new()))
    }

    fn open_dir(&self, dir: &FakeDir, name: &str) -> Result<FakeDir, FsError> {
        let path = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        let path = self.state().spelled(path);
        self.require_dir(&path)?;
        Ok(FakeDir(path))
    }

    fn is_case_insensitive(&self, _root: &FakeDir) -> Result<bool, FsError> {
        let state = self.state();
        if state.read_only {
            return Err(FsError::Io(io::ErrorKind::PermissionDenied.into()));
        }
        Ok(state.case_insensitive)
    }

    fn is_network(&self, _root: &FakeDir) -> Result<bool, FsError> {
        Ok(self.state().network)
    }

    fn create_new_in(&self, dir: &FakeDir, name: &str) -> Result<FakeTemp, FsError> {
        let target = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        let parent = parent_of(&target);
        self.require_dir(parent)?;
        let mut st = self.state();
        st.next_id += 1;
        let temp_name = format!("{TEMP_PREFIX}{}", st.next_id);
        let path = if parent.is_empty() {
            temp_name.clone()
        } else {
            format!("{parent}/{temp_name}")
        };
        let id = st.next_id;
        st.files.insert(
            path.clone(),
            FakeFile {
                id,
                data: Vec::new(),
                mtime_ns: 0,
                kind: EntryKind::File,
            },
        );
        Ok(FakeTemp {
            fs: self.clone(),
            path,
            name: temp_name,
        })
    }

    fn rename_over_in(&self, dir: &FakeDir, temp: FakeTemp, name: &str) -> Result<(), FsError> {
        let target = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        if parent_of(&target) != parent_of(&temp.path) {
            return Err(FsError::Io(io::Error::from(io::ErrorKind::InvalidInput)));
        }
        self.announce(&target);
        let mut st = self.state();
        if st.locked.contains(&target) {
            return Err(FsError::Locked);
        }
        let file = st.files.remove(&temp.path).ok_or_else(not_found)?;
        st.files.insert(target, file);
        Ok(())
    }

    fn discard_temp(&self, _dir: &FakeDir, temp: FakeTemp) -> Result<(), FsError> {
        self.state()
            .files
            .remove(&temp.path)
            .map(|_| ())
            .ok_or_else(not_found)
    }

    fn remove_stale_temp(&self, dir: &FakeDir, name: &str) -> Result<(), FsError> {
        let rel = RelPath::parse(name, self.name_profile())?;
        require_temp(&rel)?;
        let removed = self.state().files.remove(&Self::resolve(dir, &rel));
        removed.map(drop).ok_or_else(not_found)
    }

    fn create_dir(&self, dir: &FakeDir, name: &str) -> Result<FileStat, FsError> {
        let path = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        self.require_dir(parent_of(&path))?;
        let mut st = self.state();
        if st.is_taken(&path) {
            return Err(already_exists());
        }
        st.next_id += 1;
        let id = st.next_id;
        st.dirs.insert(path, id);
        Ok(dir_stat(id))
    }

    fn rename_new(&self, dir: &FakeDir, from: &str, to: &str) -> Result<(), FsError> {
        let from = Self::resolve(dir, &RelPath::parse(from, self.name_profile())?);
        let to = Self::resolve(dir, &RelPath::parse(to, self.name_profile())?);
        self.require_dir(parent_of(&to))?;
        {
            let st = self.state();
            if !st.is_taken(&from) {
                return Err(not_found());
            }
            if st.locked.contains(&from) {
                return Err(FsError::Locked);
            }
            if st.is_taken(&to) && st.spelled(to.clone()) != st.spelled(from.clone()) {
                return Err(already_exists());
            }
        }
        self.announce(&to);
        self.rename(&from, &to);
        Ok(())
    }

    fn trash(&self, dir: &FakeDir, name: &str) -> Result<(), FsError> {
        let path = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        let mut st = self.state();
        if st.trash_unavailable {
            return Err(FsError::TrashUnavailable);
        }
        if st.locked.contains(&path) {
            return Err(FsError::Locked);
        }
        if st.files.remove(&path).is_none() {
            let below = format!("{path}/");
            if st
                .files
                .keys()
                .chain(st.dirs.keys())
                .any(|p| p.starts_with(&below))
            {
                return Err(FsError::Io(io::ErrorKind::DirectoryNotEmpty.into()));
            }
            st.dirs.remove(&path).ok_or_else(not_found)?;
        }
        st.trashed.push(path);
        Ok(())
    }

    fn stat_no_follow(&self, dir: &FakeDir, name: &str) -> Result<FileStat, FsError> {
        let path = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        let st = self.state();
        let path = st.spelled(path);
        st.files
            .get(&path)
            .map(stat_of)
            .or_else(|| st.dirs.get(&path).map(|id| dir_stat(*id)))
            .ok_or_else(not_found)
    }

    /// A disk that ignores case is a Windows one here.
    fn name_profile(&self) -> FsProfile {
        if self.state().case_insensitive {
            FsProfile::WindowsNtfs
        } else {
            FsProfile::PosixCaseSensitive
        }
    }

    fn real_path(&self, path: &Path) -> Result<PathBuf, FsError> {
        Ok(path.to_owned())
    }

    fn is_cloud_managed(&self, path: &Path) -> Result<bool, FsError> {
        Ok(path.ends_with("OneDrive"))
    }

    fn open_for_read(&self, dir: &FakeDir, name: &str) -> Result<FakeSource, FsError> {
        let path = Self::resolve(dir, &RelPath::parse(name, self.name_profile())?);
        let mut st = self.state();
        let path = st.spelled(path);
        st.opened.push(path.clone());
        if st.locked.contains(&path) {
            return Err(FsError::Locked);
        }
        let file = st.files.get(&path).ok_or_else(not_found)?;
        if file.kind == EntryKind::Placeholder {
            return Err(FsError::Placeholder);
        }
        Ok(FakeSource {
            data: file.data.clone(),
            mtime_ns: file.mtime_ns,
        })
    }

    fn walk(&self, dir: &FakeDir) -> Result<DirListing, FsError> {
        self.require_dir(&dir.0)?;
        let st = self.state();
        let files = st.files.iter().map(|(path, file)| (path, stat_of(file)));
        let dirs = st.dirs.iter().map(|(path, id)| (path, dir_stat(*id)));
        let entries = files
            .chain(dirs)
            .filter(|(path, _)| parent_of(path) == dir.0)
            .map(|(path, stat)| DirEntry {
                name: path.rsplit('/').next().unwrap_or(path).to_owned(),
                stat,
            })
            .collect();
        Ok(DirListing {
            entries,
            unrepresentable: 0,
        })
    }
}
