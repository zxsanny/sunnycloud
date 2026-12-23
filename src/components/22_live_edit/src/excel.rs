//! One workbook as everybody in its room holds it: the file as it was opened. The engine that reads it runs in the
//! Office process.

use std::path::Path;

use contracts::LiveEnd;

use crate::content::NotWritten;
use crate::office::OfficeFile;

pub(crate) struct ExcelFile {
    file: OfficeFile,
}

impl ExcelFile {
    pub(crate) async fn open(office: &Path, file: Vec<u8>) -> Result<Self, LiveEnd> {
        let file = OfficeFile::open(office, office_shared::EXCEL, file).await?;
        Ok(ExcelFile { file })
    }

    pub(crate) async fn restore(office: &Path, journal: &[Vec<u8>]) -> Result<Self, LiveEnd> {
        let [state] = journal else {
            return Err(LiveEnd::Failed);
        };
        // It was opened before, so a refusal now is the process's fault, not the file's.
        ExcelFile::open(office, state.clone())
            .await
            .map_err(|_| LiveEnd::Failed)
    }

    pub(crate) fn state(&self) -> Vec<u8> {
        self.file.original().to_vec()
    }

    pub(crate) async fn save(&mut self) -> Result<Vec<u8>, NotWritten> {
        self.file.save("").await
    }
}
