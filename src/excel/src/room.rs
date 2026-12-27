//! The room of a workbook that is on the page and not on the server: a file of a vault, which the server cannot read.
//! For all others the Office process does the same.

use ooxml_opc::unzip_parts_with_limits;
use serde_json::{from_slice, to_vec};
use wasm_bindgen::prelude::*;

use crate::check::{self, MOST_UNPACKED};
use crate::state::{State, part};
use crate::{Book, Entry};

#[wasm_bindgen]
pub struct Room {
    book: Book,
    original: Vec<u8>,
}

fn text(error: impl ToString) -> JsError {
    JsError::new(&error.to_string())
}

#[wasm_bindgen]
impl Room {
    /// Opens a file, with the edits made since when the engine before this one broke.
    #[wasm_bindgen(constructor)]
    pub fn new(state: &[u8]) -> Result<Room, JsError> {
        let cut = || JsError::new("the state is cut off");
        let state = State::read(state).ok_or_else(cut)?;
        // The engine's own limit is far higher.
        unzip_parts_with_limits(state.file, MOST_UNPACKED).map_err(text)?;
        let mut book = state.book().map_err(text)?;
        let mut log = state.log;
        while !log.is_empty() {
            let (entry, rest) = part(log).ok_or_else(cut)?;
            let entry: Entry = from_slice(entry).map_err(text)?;
            book.take(&entry).map_err(text)?;
            log = rest;
        }
        Ok(Room {
            book,
            original: state.file.to_vec(),
        })
    }

    /// Takes the payload of `Edit`. The entry for the log; the message of the error is the word of `Refused`.
    pub fn edit(&mut self, payload: &[u8]) -> Result<Vec<u8>, JsError> {
        let (seen, entry) = payload
            .split_first_chunk()
            .ok_or_else(|| JsError::new("the edit is cut off"))?;
        let entry: Entry = from_slice(entry).map_err(text)?;
        let taken = self.book.propose(u64::from_le_bytes(*seen), entry);
        to_vec(&taken.map_err(|refusal| JsError::new(&refusal.code()))?).map_err(text)
    }

    /// The whole file. An error when it would have lost something that nobody took out.
    pub fn save(&self) -> Result<Vec<u8>, JsError> {
        let file = self.book.save().map_err(text)?;
        if file == self.original {
            return Ok(file);
        }
        match check::lost(&self.original, &file, &self.book.removed().join("\n")).map_err(text)? {
            Some(what) => Err(JsError::new(&what)),
            None => Ok(file),
        }
    }
}

/// The first thing the saved file lost, for a file that another engine wrote.
#[wasm_bindgen]
pub fn lost(original: &[u8], saved: &[u8]) -> Result<Option<String>, JsError> {
    check::lost(original, saved, "").map_err(text)
}
