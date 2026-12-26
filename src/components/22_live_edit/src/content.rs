//! What a room edits: the content of one file, whatever kind of file it is.

use std::path::Path;

use async_trait::async_trait;
use contracts::LiveEnd;
use sc_clock::Timestamp;

use crate::excel::ExcelFile;
use crate::room::LiveLimits;
use crate::text::{EditRefused, SharedText};
use crate::word::WordFile;

/// The content as everybody in the room holds it.
#[async_trait]
pub(crate) trait Content: Send + Sync {
    /// The kind of the file and what else is needed to write it again: bits 0 and 1 for text, 4 for a workbook, 8 for a
    /// Word document. It is
    /// kept in the journal and told to everybody who comes in.
    fn form(&self) -> u8;

    /// Merges one edit of a person. What comes back is what the journal keeps and the others get.
    async fn edit(&mut self, update: Vec<u8>) -> Result<Vec<u8>, EditRefused>;

    /// Everything a copy lacks that is as far as `known`; empty asks for all of it. All of it is also what the journal
    /// starts with.
    fn missing_from(&self, known: &[u8]) -> Result<Vec<u8>, EditRefused>;

    /// The bytes of the file as it is now.
    async fn to_file(&mut self) -> Result<Vec<u8>, NotWritten>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotWritten {
    /// The new file would lack something of the old one that nobody touched.
    Loss,
    /// It could not be checked now; it may be possible later.
    Unchecked,
    /// The content cannot be used any more; the journal has it.
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Excel,
    Word,
}

const EXCEL_FORM: u8 = 4;
pub(crate) const WORD_FORM: u8 = 8;

impl Kind {
    pub(crate) fn of_name(name: &str) -> Kind {
        let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
        if ["xlsx", "xlsm"]
            .iter()
            .any(|excel| ending.eq_ignore_ascii_case(excel))
        {
            Kind::Excel
        } else if ending.eq_ignore_ascii_case("docx") {
            Kind::Word
        } else {
            Kind::Text
        }
    }

    /// Bytes of the largest file of this kind that is opened.
    pub(crate) fn most_bytes(self, limits: &LiveLimits) -> usize {
        match self {
            Kind::Text => limits.file,
            Kind::Excel | Kind::Word => limits.office_file,
        }
    }
}

/// The content of a file nobody has open. `office` is the socket of the Office process; without one only text opens.
pub(crate) async fn open(
    kind: Kind,
    file: Vec<u8>,
    limits: &LiveLimits,
    office: Option<&Path>,
    now: Timestamp,
) -> Result<Box<dyn Content>, LiveEnd> {
    if file.len() > kind.most_bytes(limits) {
        return Err(LiveEnd::Unreadable);
    }
    match kind {
        Kind::Text => {
            let text = SharedText::open(&file).map_err(|_| LiveEnd::Unreadable)?;
            Ok(Box::new(TextFile {
                text,
                limit: limits.file,
            }))
        }
        Kind::Excel => {
            let office = office.ok_or(LiveEnd::Unreadable)?;
            Ok(Box::new(ExcelFile::open(office, file, now).await?))
        }
        Kind::Word => {
            let office = office.ok_or(LiveEnd::Unreadable)?;
            Ok(Box::new(WordFile::open(office, file).await?))
        }
    }
}

/// The content of a room from its journal: the form it had, all of it, and every edit since.
pub(crate) async fn restore(
    form: u8,
    updates: &[Vec<u8>],
    limits: &LiveLimits,
    office: Option<&Path>,
) -> Result<Box<dyn Content>, LiveEnd> {
    if form == EXCEL_FORM {
        let office = office.ok_or(LiveEnd::Failed)?;
        return Ok(Box::new(ExcelFile::restore(office, updates).await?));
    }
    if form == WORD_FORM {
        let office = office.ok_or(LiveEnd::Failed)?;
        return Ok(Box::new(WordFile::restore(office, updates).await?));
    }
    let text = SharedText::restore(form, updates.iter().map(Vec::as_slice))
        .map_err(|_| LiveEnd::Failed)?;
    Ok(Box::new(TextFile {
        text,
        limit: limits.file,
    }))
}

struct TextFile {
    text: SharedText,
    /// Bytes of the largest file an edit may make.
    limit: usize,
}

#[async_trait]
impl Content for TextFile {
    fn form(&self) -> u8 {
        self.text.form()
    }

    async fn edit(&mut self, update: Vec<u8>) -> Result<Vec<u8>, EditRefused> {
        self.text.edit(&update, self.limit)?;
        Ok(update)
    }

    fn missing_from(&self, known: &[u8]) -> Result<Vec<u8>, EditRefused> {
        self.text.missing_from(known)
    }

    async fn to_file(&mut self) -> Result<Vec<u8>, NotWritten> {
        Ok(self.text.to_file())
    }
}

#[async_trait]
impl Content for ExcelFile {
    fn form(&self) -> u8 {
        EXCEL_FORM
    }

    async fn edit(&mut self, update: Vec<u8>) -> Result<Vec<u8>, EditRefused> {
        ExcelFile::edit(self, update).await
    }

    fn missing_from(&self, known: &[u8]) -> Result<Vec<u8>, EditRefused> {
        self.state(known)
    }

    async fn to_file(&mut self) -> Result<Vec<u8>, NotWritten> {
        self.save().await
    }
}
