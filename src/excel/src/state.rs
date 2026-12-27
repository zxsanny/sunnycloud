//! The payload of `State` (contract `live_edit.md`, "A workbook").

use crate::{Book, BookError};

/// A file, and the edits made since.
pub(crate) struct State<'a> {
    /// How many entries of the log the file has in it.
    at: u64,
    now: f64,
    pub file: &'a [u8],
    /// Each entry behind its length.
    pub log: &'a [u8],
}

impl<'a> State<'a> {
    pub fn read(bytes: &'a [u8]) -> Option<Self> {
        let (at, rest) = bytes.split_first_chunk()?;
        let (now, rest) = rest.split_first_chunk()?;
        let (file, log) = part(rest)?;
        Some(State {
            at: u64::from_le_bytes(*at),
            now: f64::from_le_bytes(*now),
            file,
            log,
        })
    }

    /// The workbook before the edits of the log.
    pub fn book(&self) -> Result<Book, BookError> {
        let mut book = Book::open(self.file, self.at)?;
        book.starts_at(self.at, self.now);
        Ok(book)
    }
}

/// One part behind its length, and the rest.
pub(crate) fn part(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = bytes.split_first_chunk()?;
    rest.split_at_checked(usize::try_from(u32::from_le_bytes(*length)).ok()?)
}
