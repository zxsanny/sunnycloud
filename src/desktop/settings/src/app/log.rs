//! The log of the window: JSON lines in the folder the daemon logs to. No paths of the user and no codes.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

const FILE_NAME: &str = "settings.log";
/// Then the next start begins a new file. One old file is kept.
const MAX_BYTES: u64 = 5 * 1024 * 1024;

pub(super) fn init() -> io::Result<()> {
    let dir = state_dir()?;
    create_private(&dir)?;
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path).is_ok_and(|file| file.len() > MAX_BYTES) {
        fs::rename(&path, path.with_extension("log.1"))?;
    }
    let file = OpenOptions::new().create(true).append(true).open(&path)?;
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_current_span(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(Mutex::new(file))
        .try_init()
        .map_err(io::Error::other)
}

/// The daemon's state folder (14 §5).
fn state_dir() -> io::Result<PathBuf> {
    base_dir()
        .filter(|base| base.is_absolute())
        .map(|base| base.join("sunnycloud"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no folder for the log"))
}

#[cfg(windows)]
fn base_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn base_dir() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join("Library/Application Support"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn base_dir() -> Option<PathBuf> {
    let from_xdg = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
    from_xdg
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".local").join("state")))
}

fn create_private(dir: &std::path::Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}
