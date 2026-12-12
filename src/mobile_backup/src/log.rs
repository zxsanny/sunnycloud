//! The app's log (17 §9): the core's events as plain lines in a file of the app's own storage, the newest kept. No file
//! names and no tokens are logged; asset ids only at DEBUG, which only debug builds write. "Share diagnostics" hands
//! out what [`diagnostics`] reads, after the user confirmed it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::Subscriber;
use tracing::level_filters::LevelFilter;

const FILE_NAME: &str = "backup.log";
const OLD_FILE_NAME: &str = "backup.log.1";
/// Past this the file is renamed to [`OLD_FILE_NAME`] and a new one begun, so both together hold at most twice this. The
/// diagnostics go out as text in one share intent, which stays well under Android's 1 MB limit.
pub const FILE_BYTES: u64 = 48 * 1024;

/// Lines that could not be written. A failed write never stops a run; it is counted and shown in the diagnostics.
static FAILED_WRITES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
#[cfg_attr(feature = "uniffi", uniffi(flat_error))]
pub enum LogError {
    #[error("the log file could not be opened")]
    Unavailable,
    #[error("the log was already set up")]
    AlreadySet,
}

/// Sets up the log of the process in `dir`, once: INFO and above, DEBUG too in a debug build.
#[cfg_attr(feature = "uniffi", uniffi::export)]
pub fn init_logging(dir: String) -> Result<(), LogError> {
    let level = if cfg!(debug_assertions) {
        LevelFilter::DEBUG
    } else {
        LevelFilter::INFO
    };
    let subscriber = log_subscriber(Path::new(&dir), level).map_err(|_| LogError::Unavailable)?;
    tracing::subscriber::set_global_default(subscriber).map_err(|_| LogError::AlreadySet)
}

/// The log of `dir`, the older file first, after a line with the number of lines that could not be written.
#[cfg_attr(feature = "uniffi", uniffi::export)]
pub fn diagnostics(dir: String) -> String {
    let dir = Path::new(&dir);
    let mut text = format!(
        "mobile_backup {}; log lines not written: {}\n",
        env!("CARGO_PKG_VERSION"),
        FAILED_WRITES.load(Ordering::Relaxed)
    );
    for name in [OLD_FILE_NAME, FILE_NAME] {
        match fs::read(dir.join(name)) {
            Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => text.push_str(&format!("{name} could not be read: {error}\n")),
        }
    }
    text
}

/// The subscriber [`init_logging`] installs, for a test to install it for its own thread.
pub fn log_subscriber(
    dir: &Path,
    level: LevelFilter,
) -> io::Result<impl Subscriber + Send + Sync + 'static> {
    let file = LogFile::open(dir.join(FILE_NAME), dir.join(OLD_FILE_NAME))?;
    Ok(tracing_subscriber::fmt()
        .with_ansi(false)
        .with_target(false)
        .with_max_level(level)
        .with_writer(Mutex::new(file))
        .finish())
}

/// The log file and the one before it. Gets whole lines from the formatter.
struct LogFile {
    path: PathBuf,
    old: PathBuf,
    file: File,
    len: u64,
}

impl LogFile {
    fn open(path: PathBuf, old: PathBuf) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let len = file.metadata()?.len();
        Ok(Self {
            path,
            old,
            file,
            len,
        })
    }

    fn append(&mut self, line: &[u8]) -> io::Result<()> {
        // A line longer than a whole file is cut, so that the cap holds.
        let line = &line[..line.len().min(FILE_BYTES as usize)];
        let added = line.len() as u64;
        if self.len > 0 && self.len + added > FILE_BYTES {
            fs::rename(&self.path, &self.old)?;
            *self = Self::open(self.path.clone(), self.old.clone())?;
        }
        self.file.write_all(line)?;
        self.len += added;
        Ok(())
    }
}

impl Write for LogFile {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        if self.append(line).is_err() {
            FAILED_WRITES.fetch_add(1, Ordering::Relaxed);
        }
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_more_lines_than_fit_leave_both_files_within_the_cap_and_keep_the_newest() {
        // Arrange
        let dir = tempfile::tempdir().expect("dir");
        let mut file = LogFile::open(dir.path().join(FILE_NAME), dir.path().join(OLD_FILE_NAME))
            .expect("file");
        let lines = 20 * FILE_BYTES / 40;

        // Act
        let mut largest = 0;
        for number in 0..lines {
            file.write_all(format!("line {number:>10} of the long run\n").as_bytes())
                .expect("write");
            largest = largest.max(on_disk(dir.path()));
        }
        let text = diagnostics(dir.path().to_string_lossy().into_owned());

        // Assert
        assert!(largest <= 2 * FILE_BYTES, "{largest} bytes on disk");
        assert!(text.ends_with(&format!("line {:>10} of the long run\n", lines - 1)));
        assert!(
            !text.contains("line          0 of"),
            "the oldest lines are gone"
        );
    }

    #[test]
    fn a_line_longer_than_a_file_is_cut_to_the_cap() {
        // Arrange
        let dir = tempfile::tempdir().expect("dir");
        let mut file = LogFile::open(dir.path().join(FILE_NAME), dir.path().join(OLD_FILE_NAME))
            .expect("file");

        // Act
        file.write_all(&vec![b'x'; 3 * FILE_BYTES as usize])
            .expect("write");

        // Assert
        assert_eq!(on_disk(dir.path()), FILE_BYTES);
    }

    fn on_disk(dir: &Path) -> u64 {
        [FILE_NAME, OLD_FILE_NAME]
            .iter()
            .filter_map(|name| fs::metadata(dir.join(name)).ok())
            .map(|meta| meta.len())
            .sum()
    }
}
