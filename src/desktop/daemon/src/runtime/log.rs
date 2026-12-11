//! The log: JSON lines in a file of the state folder, and on the terminal when there is one.

use std::fs::{self, File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing::level_filters::LevelFilter;

const FILE_NAME: &str = "daemon.log";
/// Then the file gets another name and a new one is begun. One old file is kept.
const MAX_BYTES: u64 = 5 * 1024 * 1024;

/// `debug` also logs paths of the user's files.
pub fn init(dir: &Path, level: LevelFilter) -> io::Result<()> {
    let file = RotatingFile::open(dir.join(FILE_NAME), MAX_BYTES)?;
    let sink = Sink {
        file,
        terminal: io::stderr().is_terminal(),
    };
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_current_span(false)
        .with_max_level(level)
        .with_writer(Mutex::new(sink))
        .try_init()
        .map_err(io::Error::other)
}

struct Sink {
    file: RotatingFile,
    terminal: bool,
}

/// Gets whole lines.
impl Write for Sink {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        if self.terminal {
            io::stderr().write_all(line)?;
        }
        self.file.append(line)?;
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.file.flush()
    }
}

struct RotatingFile {
    path: PathBuf,
    file: File,
    len: u64,
    max: u64,
}

impl RotatingFile {
    fn open(path: PathBuf, max: u64) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let len = file.metadata()?.len();
        Ok(Self {
            path,
            file,
            len,
            max,
        })
    }

    fn append(&mut self, line: &[u8]) -> io::Result<()> {
        let added = line.len() as u64;
        if self.len > 0 && self.len + added > self.max {
            fs::rename(&self.path, self.path.with_extension("log.1"))?;
            *self = Self::open(self.path.clone(), self.max)?;
        }
        self.file.write_all(line)?;
        self.len += added;
        Ok(())
    }
}
