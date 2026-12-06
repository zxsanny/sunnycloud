//! The check of one stored file against its record through the reader's own verification: the header, the data key
//! unwrapped once, every chunk tag with its last-chunk flag, and the file length (ADR-006, ADR-019). No second
//! decrypt path and no digest of its own; the plaintext of each chunk is wiped as soon as its tag verified.

use std::fs::File;
use std::sync::Arc;

use contracts::{BlobError, BlobRef, StoredCheck};
use zeroize::Zeroize;

use crate::keyring::MasterKeyring;
use crate::layout::BlobLayout;
use crate::reader::ReadProbe;
use crate::reader::file::OpenedBlob;

/// The layout the record declares; a negative size or one past the chunk counter is `OutOfRange`, as for a read.
pub(super) fn layout_of(blob: &BlobRef) -> Result<BlobLayout, BlobError> {
    let size = u64::try_from(blob.size).map_err(|_| BlobError::OutOfRange)?;
    BlobLayout::new(size).map_err(|_| BlobError::OutOfRange)
}

/// Blocking. `Corrupt` anywhere (header, a chunk, a cut or a longer file) is `Failed`; any other failure is an error
/// and no verdict. The caller has made sure the ring holds the record's key id, so `KeyUnavailable` here means a
/// wrapped key that does not open under a held key: the record, not the file, is wrong.
pub(super) fn check_file(
    file: File,
    keyring: &MasterKeyring,
    probe: Arc<ReadProbe>,
    blob: &BlobRef,
    layout: BlobLayout,
) -> Result<StoredCheck, BlobError> {
    let key_material = (blob.wrapped_key.as_slice(), blob.master_key_id);
    let opened =
        match OpenedBlob::from_file(file, keyring, probe, key_material, blob.blob_id, layout) {
            Ok(opened) => opened,
            Err(BlobError::Corrupt) => return Ok(StoredCheck::Failed),
            Err(error) => return Err(error),
        };
    for index in 0..layout.chunk_count() {
        match opened.read_chunk(index) {
            Ok(mut plain) => plain.zeroize(),
            Err(BlobError::Corrupt) => return Ok(StoredCheck::Failed),
            Err(error) => return Err(error),
        }
    }
    Ok(StoredCheck::Passed)
}
