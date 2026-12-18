//! The removal keeper's own files in `<book root>/<data server id>/` (D22: files, no database), owner-only like the
//! owners folder beside them. Each is written whole to a temporary name, synced and renamed, then the folder synced:
//! - `waiting`: one line per held copy whose file the main server no longer keeps,
//!   `<blob id> <first seen, microseconds on this server's clock> <kind u|d> <w waiting | k kept>`;
//! - `stop`: the mass-deletion stop, `<start, microseconds> <count>`; it survives a restart until released or kept;
//! - `released`: when the admin last released a stop, `<microseconds>`; only files seen gone after it count again.
//!
//! A file that does not read back as written is an error, never taken as empty. Every call is blocking.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use sc_clock::Timestamp;
use uuid::Uuid;

use super::owners::Kind;
use crate::owner_files;

const WAITING: &str = "waiting";
const LOCK: &str = ".lock";
const STOP: &str = "stop";
const RELEASED: &str = "released";

/// One held copy whose file is gone on the main server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry {
    pub first_seen: Timestamp,
    pub kind: Kind,
    /// The admin kept it after a stop: never removed, never counted again.
    pub kept: bool,
}

/// A mass-deletion stop: when it was set and how many user files were seen gone in the window then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MassDeleteStop {
    pub started_at: Timestamp,
    pub count: u64,
}

#[derive(Clone)]
pub(super) struct Book {
    folder: PathBuf,
}

impl Book {
    pub fn new(book_root: &Path, data_server_id: Uuid) -> Self {
        Book {
            folder: book_root.join(data_server_id.to_string()),
        }
    }

    /// Holds this book against another process (an operator command beside the run loop) until the file drops: a
    /// step reads the waiting list and writes it back later, so the two must not overlap.
    pub fn lock(&self) -> io::Result<std::fs::File> {
        owner_files::create_folder(&self.folder)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join(LOCK))?;
        rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)?;
        Ok(file)
    }

    pub fn waiting(&self) -> io::Result<BTreeMap<Uuid, Entry>> {
        let Some(text) = self.text(WAITING)? else {
            return Ok(BTreeMap::new());
        };
        text.lines()
            .filter(|line| !line.is_empty())
            .map(|line| parse_entry(line).ok_or_else(|| corrupt(WAITING)))
            .collect()
    }

    pub fn write_waiting(&self, waiting: &BTreeMap<Uuid, Entry>) -> io::Result<()> {
        let mut text = String::with_capacity(waiting.len() * 64);
        for (blob_id, entry) in waiting {
            let state = if entry.kept { 'k' } else { 'w' };
            text.push_str(&format!(
                "{blob_id} {} {} {state}\n",
                entry.first_seen.as_unix_micros(),
                entry.kind.code()
            ));
        }
        self.write(WAITING, &text)
    }

    pub fn stop(&self) -> io::Result<Option<MassDeleteStop>> {
        let Some(text) = self.text(STOP)? else {
            return Ok(None);
        };
        let mut parts = text.split_whitespace();
        let started = parts.next().and_then(|part| part.parse::<i64>().ok());
        let count = parts.next().and_then(|part| part.parse::<u64>().ok());
        match (started, count, parts.next()) {
            (Some(started), Some(count), None) => Ok(Some(MassDeleteStop {
                started_at: Timestamp::from_unix_micros(started),
                count,
            })),
            _ => Err(corrupt(STOP)),
        }
    }

    pub fn write_stop(&self, stop: MassDeleteStop) -> io::Result<()> {
        let text = format!("{} {}\n", stop.started_at.as_unix_micros(), stop.count);
        self.write(STOP, &text)
    }

    pub fn remove_stop(&self) -> io::Result<()> {
        owner_files::remove(&self.folder, STOP)
    }

    pub fn released(&self) -> io::Result<Option<Timestamp>> {
        let Some(text) = self.text(RELEASED)? else {
            return Ok(None);
        };
        text.trim()
            .parse::<i64>()
            .map(|micros| Some(Timestamp::from_unix_micros(micros)))
            .map_err(|_| corrupt(RELEASED))
    }

    pub fn write_released(&self, at: Timestamp) -> io::Result<()> {
        self.write(RELEASED, &format!("{}\n", at.as_unix_micros()))
    }

    fn text(&self, name: &str) -> io::Result<Option<String>> {
        match owner_files::read(&self.folder, name)? {
            Some(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| corrupt(name)),
            None => Ok(None),
        }
    }

    fn write(&self, name: &str, text: &str) -> io::Result<()> {
        owner_files::create_folder(&self.folder)?;
        owner_files::write_file(&self.folder, name, text.as_bytes())
    }
}

fn parse_entry(line: &str) -> Option<(Uuid, Entry)> {
    let mut parts = line.split(' ');
    let blob_id = Uuid::try_parse(parts.next()?).ok()?;
    let first_seen = Timestamp::from_unix_micros(parts.next()?.parse().ok()?);
    let kind = Kind::from_code(parts.next()?)?;
    let kept = match parts.next()? {
        "w" => false,
        "k" => true,
        _ => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((
        blob_id,
        Entry {
            first_seen,
            kind,
            kept,
        },
    ))
}

fn corrupt(name: &str) -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        format!("removal file {name} does not read back"),
    )
}
