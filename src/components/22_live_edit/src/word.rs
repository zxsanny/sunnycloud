//! One Word document as everybody in its room holds it: the file it was opened from, a state everybody edits together,
//! and the edits since. The engine that merges and saves runs in the Office process; the server only keeps the bytes.

use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use contracts::LiveEnd;
use office_shared::{split, word as ask};
use sc_observability::log_warn;

use crate::content::{Content, NotWritten, WORD_FORM};
use crate::office::{OfficeError, OfficeFile};
use crate::text::EditRefused;

/// The first state comes with a try whether the file can be saved.
const STATE_WAIT: Duration = Duration::from_secs(60);
const EDIT_WAIT: Duration = Duration::from_secs(15);

pub(crate) struct WordFile {
    file: OfficeFile,
    state: Vec<u8>,
    /// Edits that `state` does not have.
    since: Vec<Vec<u8>>,
}

impl WordFile {
    pub(crate) async fn open(office: &Path, file: Vec<u8>) -> Result<Self, LiveEnd> {
        let mut file = OfficeFile::open(office, office_shared::WORD, file).await?;
        let state = file.engine.ask(ask::STATE, &[], STATE_WAIT).await;
        let state = state.map_err(|error| {
            log_warn!("a word document cannot be edited", err = &error);
            LiveEnd::Unreadable
        })?;
        Ok(WordFile {
            file,
            state,
            since: Vec::new(),
        })
    }

    /// From a journal: what [`Content::missing_from`] gave for nothing known, and the edits since.
    pub(crate) async fn restore(office: &Path, journal: &[Vec<u8>]) -> Result<Self, LiveEnd> {
        let (whole, edits) = journal.split_first().ok_or(LiveEnd::Failed)?;
        let (file, states) = split(whole).ok_or(LiveEnd::Failed)?;
        let (state, mut rest) = split(states).ok_or(LiveEnd::Failed)?;
        let mut since = Vec::new();
        while !rest.is_empty() {
            let (edit, after) = split(rest).ok_or(LiveEnd::Failed)?;
            since.push(edit.to_vec());
            rest = after;
        }
        since.extend(edits.iter().cloned());
        // It was opened before, so a refusal now is the process's fault, not the file's.
        let mut file = OfficeFile::open(office, office_shared::WORD, file.to_vec())
            .await
            .map_err(|_| LiveEnd::Failed)?;
        let mut all = Vec::new();
        push(&mut all, state);
        since.iter().for_each(|edit| push(&mut all, edit));
        let followed = file.engine.ask(ask::FOLLOW, &[&all], STATE_WAIT).await;
        followed.map_err(|error| {
            log_warn!("a word document was not opened again", err = &error);
            LiveEnd::Failed
        })?;
        Ok(WordFile {
            file,
            state: state.to_vec(),
            since,
        })
    }
}

#[async_trait]
impl Content for WordFile {
    fn form(&self) -> u8 {
        WORD_FORM
    }

    async fn edit(&mut self, update: Vec<u8>) -> Result<Vec<u8>, EditRefused> {
        let merged = self.file.engine.ask(ask::EDIT, &[&update], EDIT_WAIT).await;
        merged.map_err(|error| {
            log_warn!("an edit ended the engine of its document", err = &error);
            EditRefused::Broken
        })?;
        self.since.push(update.clone());
        Ok(update)
    }

    /// The file, the state and the edits since, each behind its length. A copy that knows anything has the file, and
    /// gets it empty; what else it has already does no harm.
    fn missing_from(&self, known: &[u8]) -> Result<Vec<u8>, EditRefused> {
        let file = if known.is_empty() {
            self.file.original()
        } else {
            &[]
        };
        let mut whole = Vec::with_capacity(file.len() + self.state.len());
        push(&mut whole, file);
        push(&mut whole, &self.state);
        self.since.iter().for_each(|edit| push(&mut whole, edit));
        Ok(whole)
    }

    async fn to_file(&mut self) -> Result<Vec<u8>, NotWritten> {
        let file = self.file.save(b"").await?;
        if !self.since.is_empty() {
            let state: Result<_, OfficeError> =
                self.file.engine.ask(ask::STATE, &[], EDIT_WAIT).await;
            self.state = state.map_err(|error| {
                log_warn!("the state of a document was not read", err = &error);
                NotWritten::Broken
            })?;
            self.since.clear();
        }
        Ok(file)
    }
}

fn push(list: &mut Vec<u8>, bytes: &[u8]) {
    // A file and an edit have come through smaller limits, so the length always fits.
    let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    list.extend_from_slice(&length.to_le_bytes());
    list.extend_from_slice(bytes);
}
