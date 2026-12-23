use betteroffice_xlsx::{Error, Workbook};

#[derive(Debug, thiserror::Error)]
pub enum BookError {
    #[error("not a workbook this engine reads: {0}")]
    Unreadable(Error),
    #[error("the workbook cannot be written: {0}")]
    Unwritable(Error),
}

/// One open workbook. It knows nothing of who edits it or where its file lies.
pub struct Book {
    workbook: Workbook,
}

impl Book {
    pub fn open(file: &[u8]) -> Result<Self, BookError> {
        let workbook = Workbook::open(file).map_err(BookError::Unreadable)?;
        Ok(Book { workbook })
    }

    /// The whole file as it is now. Parts nobody changed keep the bytes they came with.
    pub fn save(&self) -> Result<Vec<u8>, BookError> {
        self.workbook.save().map_err(BookError::Unwritable)
    }
}
