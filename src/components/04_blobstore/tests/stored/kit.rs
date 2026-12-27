//! What the stored-form tests add to the reader's rig: the port in both roles, candidate bodies, the files of one
//! blob's folder, and blobs written under a second master key.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use contracts::{
    BlobError, BlobRef, BlobRegistry as _, BlobWriter as _, ByteStream, OfferOutcome,
    RegisterState, StoredBlobs as _, StreamError, WrittenOrPlanned,
};
use futures_core::Stream;
use sc_audit::AuditWriter;
use sc_db::Scope;
use sc_testdb::clock_at_start;
use sunnycloud_blobstore::{
    BlobstoreConfig, FileBlobReader, FileBlobWriter, FileStoredBlobs, MasterKeyring, SyncBarrier,
};
use uuid::Uuid;

use crate::stored::support::{Rig, config, consume};

pub const SECOND_KEY: [u8; 32] = [0x33; 32];
const PIECE: usize = 100_000;

pub fn rig_config(rig: &Rig) -> BlobstoreConfig {
    config(&rig.volume, &rig._scratch.0.join("master.key"), 16)
}

/// The data server role: no database writes.
pub fn data_server(rig: &Rig) -> FileStoredBlobs {
    FileStoredBlobs::new(&rig_config(rig), Arc::clone(&rig.keyring)).expect("stored blobs")
}

/// The main server role: the unavailable mark is cleared in the rig's database.
pub fn main_server(rig: &Rig) -> FileStoredBlobs {
    data_server(rig).with_unavailable_marks(rig.api.clone())
}

/// Another reader over the rig's volume and database.
pub fn new_reader(rig: &Rig) -> FileBlobReader {
    FileBlobReader::new(
        &rig_config(rig),
        Arc::clone(&rig.keyring),
        rig.api.clone(),
        AuditWriter::new(rig.api.clone(), clock_at_start()),
        clock_at_start(),
    )
    .expect("reader")
}

struct Pieces(VecDeque<Result<Bytes, StreamError>>);

impl Stream for Pieces {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.get_mut().0.pop_front())
    }
}

fn pieces(bytes: &[u8]) -> VecDeque<Result<Bytes, StreamError>> {
    bytes
        .chunks(PIECE)
        .map(|piece| Ok(Bytes::copy_from_slice(piece)))
        .collect()
}

pub fn body(bytes: &[u8]) -> ByteStream {
    Box::pin(Pieces(pieces(bytes)))
}

/// Yields its pieces, then waits for ever: a transfer that stalls until its offer is dropped.
struct Stalled(VecDeque<Result<Bytes, StreamError>>);

impl Stream for Stalled {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.get_mut().0.pop_front() {
            Some(item) => Poll::Ready(Some(item)),
            None => Poll::Pending,
        }
    }
}

/// The first half of `bytes`, then nothing more: the offer is cancelled while it waits.
pub fn stalled_body(bytes: &[u8]) -> ByteStream {
    Box::pin(Stalled(pieces(&bytes[..bytes.len() / 2])))
}

/// The first half of `bytes`, then a failure of the source: a transfer cut on the way.
pub fn cut_body(bytes: &[u8]) -> ByteStream {
    let mut items = pieces(&bytes[..bytes.len() / 2]);
    items.push_back(Err(StreamError::Source("link lost".into())));
    Box::pin(Pieces(items))
}

pub async fn offer(
    stored: &FileStoredBlobs,
    blob: &BlobRef,
    candidate: &[u8],
) -> Result<OfferOutcome, BlobError> {
    stored
        .offer(blob, candidate.len() as u64, body(candidate))
        .await
}

pub async fn read_stored(
    stored: &FileStoredBlobs,
    blob_id: Uuid,
    range: Option<contracts::ByteRange>,
) -> Result<Vec<u8>, BlobError> {
    let consumed = consume(stored.open_stored(blob_id, range).await?).await;
    assert!(consumed.error.is_none(), "stored stream failed");
    Ok(consumed.bytes)
}

/// The names in the folder of `blob_id`, sorted; an absent folder is empty.
pub fn folder_names(rig: &Rig, blob_id: Uuid) -> Vec<String> {
    let folder: PathBuf = rig
        .path(blob_id)
        .parent()
        .expect("blob path has a folder")
        .to_path_buf();
    let mut names: Vec<String> = match fs::read_dir(&folder) {
        Ok(entries) => entries
            .map(|entry| {
                entry
                    .expect("folder entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => panic!("folder not listed: {error}"),
    };
    names.sort();
    names
}

/// The rig's master key as id 1 and [`SECOND_KEY`] as id 2, id 2 current, on the rig's volume and database.
pub async fn keyring_with_second_key(rig: &Rig) -> (BlobstoreConfig, Arc<MasterKeyring>) {
    let second = rig._scratch.0.join("second.key");
    fs::write(&second, SECOND_KEY).expect("second key file");
    let mut config = rig_config(rig);
    config.master_key_ring = Some(format!("2={}", second.display()));
    config.master_key_current = Some(2);
    let audit = AuditWriter::new(rig.api.clone(), clock_at_start());
    let keyring = Arc::new(MasterKeyring::new(config.clone(), rig.api.clone(), audit));
    keyring
        .load_and_verify()
        .await
        .expect("ring with key 2 starts");
    (config, keyring)
}

/// A committed blob of `data` written by a writer of `keyring`.
pub async fn store_with(
    rig: &Rig,
    config: &BlobstoreConfig,
    keyring: Arc<MasterKeyring>,
    data: &[u8],
) -> BlobRef {
    let writer =
        FileBlobWriter::new(config, keyring, SyncBarrier::new(Duration::ZERO)).expect("writer");
    let written = writer
        .write_complete(rig.account, data.len() as i64, body(data))
        .await
        .expect("blob is written");
    let blob = BlobRef {
        blob_id: written.plan.blob_id,
        size: written.size,
        wrapped_key: written.plan.wrapped_key.clone(),
        master_key_id: written.plan.master_key_id,
    };
    rig.api
        .run(Scope::Account(rig.account), async |tx| {
            rig.registry
                .register_in_tx(
                    tx,
                    rig.account,
                    WrittenOrPlanned::Written(written.clone()),
                    RegisterState::Committed,
                )
                .await
        })
        .await
        .expect("blob row");
    blob
}
