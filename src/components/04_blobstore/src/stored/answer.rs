//! `StoredAnswers`: HMAC-SHA-256 over the stored bytes of the own file, worked out in the same pass that authenticates
//! every chunk, so a damaged own file never becomes the expected answer (decision D68). Nothing is kept: the key is new
//! for every question.

use std::fs::File;
use std::sync::Arc;

use contracts::{BlobError, BlobRef, StoredAnswer, StoredAnswers, async_trait};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroize;

use super::check::layout_of;
use super::{FileStoredBlobs, io_error};
use crate::keyring::MasterKeyring;
use crate::layout::BlobLayout;
use crate::path::blob_path;
use crate::reader::ReadProbe;
use crate::reader::file::OpenedBlob;

#[async_trait]
impl StoredAnswers for FileStoredBlobs {
    fn stored_len_of(&self, size: i64) -> Result<u64, BlobError> {
        let size = u64::try_from(size).map_err(|_| BlobError::OutOfRange)?;
        let layout = BlobLayout::new(size).map_err(|_| BlobError::OutOfRange)?;
        Ok(layout.file_len())
    }

    async fn answer(&self, blob: &BlobRef, key: &[u8; 32]) -> Result<StoredAnswer, BlobError> {
        let layout = layout_of(blob)?;
        if !self.keyring.holds_key(blob.master_key_id) {
            return Ok(StoredAnswer::KeyNotHeld);
        }
        let (path, keyring, probe) = (
            blob_path(&self.root, blob.blob_id),
            Arc::clone(&self.keyring),
            Arc::clone(&self.probe),
        );
        let (record, key) = (blob.clone(), *key);
        self.blocking(blob.blob_id, move || {
            let file = File::open(path).map_err(|error| io_error(error, record.blob_id))?;
            digest(file, &keyring, probe, &record, layout, &key)
        })
        .await
    }
}

/// Blocking.
fn digest(
    file: File,
    keyring: &MasterKeyring,
    probe: Arc<ReadProbe>,
    blob: &BlobRef,
    layout: BlobLayout,
    key: &[u8; 32],
) -> Result<StoredAnswer, BlobError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| BlobError::OutOfRange)?;
    let key_material = (blob.wrapped_key.as_slice(), blob.master_key_id);
    let opened =
        match OpenedBlob::from_file(file, keyring, probe, key_material, blob.blob_id, layout) {
            Ok(opened) => opened,
            Err(BlobError::Corrupt) => return Ok(StoredAnswer::OwnFileDamaged),
            Err(error) => return Err(error),
        };
    mac.update(&opened.header_bytes()?);
    for index in 0..layout.chunk_count() {
        match opened.read_chunk_with(index, |sealed| mac.update(sealed)) {
            Ok(mut plain) => plain.zeroize(),
            Err(BlobError::Corrupt) => return Ok(StoredAnswer::OwnFileDamaged),
            Err(error) => return Err(error),
        }
    }
    Ok(StoredAnswer::Digest(mac.finalize().into_bytes().into()))
}
