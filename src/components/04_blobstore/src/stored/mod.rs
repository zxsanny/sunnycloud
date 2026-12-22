//! The `StoredBlobs` port: a file in its stored (encrypted) form, for copies and repairs between servers (ADR-019).
//!
//! Stored bytes leave as they lie on the volume; nothing is decrypted to hand them out. A check runs the reader's
//! own chunk verification, so it needs the record's master key: a key id the ring does not hold is looked up before
//! any file is read and is `KeyNotHeld`, never damage. An offer installs a candidate only when it passes and the held
//! file does not, through a staged file and one rename. The same type serves the main server and every data server;
//! only the main server, whose database is writable, clears a file's marks (`with_unavailable_marks`). Which
//! files may be offered at all (not uploading, not being collected) is the caller's rule; 04 reads no such state.
//! `volume_usage` sums the installed blob files and reads the free space, for a data server's space rules (`usage.rs`).
//! `held_ids` pages the installed blob files' ids in id order and `remove_held` removes one held copy (`held.rs`); both
//! serve a data server's removals on its own volume (AZ-4514).

mod answer;
mod check;
pub(crate) mod held;
mod mark_repo;
mod relay;
mod stage;
mod stream;
mod usage;

use std::fs::File;
use std::io::{self, ErrorKind, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;

use contracts::{
    BlobError, BlobRef, ByteRange, ByteStream, LentReader, OfferOutcome, StoredCheck, VolumeUsage,
    async_trait,
};
use sc_db::Db;
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

use crate::config::BlobstoreConfig;
use crate::error::{BlobIds, blob_error_from_db, blob_error_from_io, blob_io_failure};
use crate::keyring::MasterKeyring;
use crate::layout::BlobLayout;
use crate::moved::{MovedOutFiles, moved_repo};
use crate::path::blob_path;
use crate::reader::ReadProbe;
use crate::reader::file::blob_ids;
use crate::shared_space::BlobVolumeSpace;
use crate::writer::{admit, free_floor, volume_space};
use check::check_file;
pub(crate) use check::layout_of;
use stage::{Stage, StageCleanup};
use stream::StoredStream;

/// Each takes a thread for as long as it lasts.
const RELAYS: usize = 8;
pub(crate) use usage::held_bytes;

pub struct FileStoredBlobs {
    root: PathBuf,
    keyring: Arc<MasterKeyring>,
    reserve: u64,
    reserve_percent: u64,
    probe: Arc<ReadProbe>,
    /// The main server's database, where an installed or passing file's unavailable mark is cleared; absent on a
    /// data server.
    marks: Option<Db>,
    /// With `marks`: files that moved out are handed on from the lent computers that hold them (AZ-4749).
    lent: Option<Arc<dyn LentReader>>,
    /// Transfers of moved files to data servers at the same time.
    relays: Arc<Semaphore>,
    /// Held while a file is put in place and its marks are cleared, and while a file that moved out is deleted.
    swaps: Arc<Mutex<()>>,
}

impl FileStoredBlobs {
    /// `config.blob_root` is required. Staging a candidate respects the same free-space floor as an upload.
    pub fn new(config: &BlobstoreConfig, keyring: Arc<MasterKeyring>) -> Result<Self, BlobError> {
        let root = config
            .blob_root
            .as_deref()
            .filter(|root| !root.is_empty())
            .ok_or_else(|| blob_io_failure(ErrorKind::InvalidInput, BlobIds::default()))?;
        Ok(FileStoredBlobs {
            root: PathBuf::from(root),
            keyring,
            reserve: config.blob_free_reserve,
            reserve_percent: config.blob_free_reserve_percent,
            probe: Arc::default(),
            marks: None,
            lent: None,
            relays: Arc::new(Semaphore::new(RELAYS)),
            swaps: Arc::default(),
        })
    }

    /// Main server role: an offer that installs a candidate, or finds the held file passing, clears the file's
    /// unavailable mark in `db`.
    pub fn with_unavailable_marks(mut self, db: Db) -> Self {
        self.marks = Some(db);
        self
    }

    /// Main server role, with the marks: files that moved out are read through `lent`.
    pub fn with_lent(mut self, lent: Arc<dyn LentReader>) -> Self {
        self.lent = Some(lent);
        self
    }

    /// The record of a file that is not here because it moved out, and who to ask for it.
    async fn moved_out(
        &self,
        blob_id: Uuid,
    ) -> Result<Option<(BlobRef, Arc<dyn LentReader>)>, BlobError> {
        let (Some(db), Some(lent)) = (&self.marks, &self.lent) else {
            return Ok(None);
        };
        let record = moved_repo::record(db, blob_id)
            .await
            .map_err(|error| blob_error_from_db(error, blob_ids(blob_id)))?;
        Ok(record.and_then(|(blob, moved_out)| moved_out.then(|| (blob, Arc::clone(lent)))))
    }

    /// The way files leave this disk, for the main server role; `space` is the one the writer admits with.
    pub fn moved_files(&self, db: Db, space: Arc<BlobVolumeSpace>) -> MovedOutFiles {
        MovedOutFiles::new(
            self.root.clone(),
            db,
            space,
            Arc::clone(&self.swaps),
            (Arc::clone(&self.keyring), self.lent.clone()),
        )
    }

    async fn blocking<T: Send + 'static>(
        &self,
        blob_id: Uuid,
        job: impl FnOnce() -> Result<T, BlobError> + Send + 'static,
    ) -> Result<T, BlobError> {
        tokio::task::spawn_blocking(job)
            .await
            .map_err(|_| blob_io_failure(ErrorKind::Other, blob_ids(blob_id)))?
    }

    /// The held file against its record; the caller has checked that the ring holds the key id.
    async fn check_held_file(
        &self,
        blob: &BlobRef,
        layout: BlobLayout,
    ) -> Result<StoredCheck, BlobError> {
        let (path, keyring, probe) = (
            blob_path(&self.root, blob.blob_id),
            Arc::clone(&self.keyring),
            Arc::clone(&self.probe),
        );
        let record = blob.clone();
        self.blocking(blob.blob_id, move || {
            let file = File::open(path).map_err(|error| io_error(error, record.blob_id))?;
            check_file(file, &keyring, probe, &record, layout)
        })
        .await
    }

    async fn clear_mark(&self, blob_id: Uuid) -> Result<(), BlobError> {
        let Some(db) = &self.marks else {
            return Ok(());
        };
        mark_repo::clear_marks(db, blob_id)
            .await
            .map_err(|error| blob_error_from_db(error, blob_ids(blob_id)))
    }

    /// A candidate of `stored_len` bytes fits above the free-space floor.
    async fn admit(&self, blob_id: Uuid, stored_len: u64) -> Result<(), BlobError> {
        let (root, reserve, percent) = (self.root.clone(), self.reserve, self.reserve_percent);
        self.blocking(blob_id, move || {
            let space = volume_space(&root).map_err(|error| io_error(error, blob_id))?;
            admit(
                space.available,
                stored_len,
                free_floor(reserve, percent, space.total),
            )
        })
        .await
    }

    /// Stages, checks and installs; the staged file is removed whenever nothing was installed, also when this future
    /// is dropped mid-transfer.
    async fn stage_and_install(
        &self,
        blob: &BlobRef,
        layout: BlobLayout,
        body: ByteStream,
    ) -> Result<OfferOutcome, BlobError> {
        let blob_id = blob.blob_id;
        let (stage, file, mut cleanup) = self.create_stage(blob_id).await?;
        let outcome = self.fill_and_check(&stage, file, blob, layout, body).await;
        if matches!(outcome, Ok(OfferOutcome::Installed)) {
            cleanup.disarm();
        }
        outcome
    }

    /// A new staging file and its guard, made together: whoever drops the answer unused, this future or the blocking job
    /// whose caller is gone, removes the file.
    async fn create_stage(&self, blob_id: Uuid) -> Result<(Stage, File, StageCleanup), BlobError> {
        let root = self.root.clone();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let made = Stage::create(&root, blob_id).map(|(stage, file)| {
                let cleanup = stage.cleanup();
                (stage, file, cleanup)
            });
            drop(sender.send(made));
        });
        receiver
            .await
            .map_err(|_| blob_io_failure(ErrorKind::Other, blob_ids(blob_id)))?
    }

    async fn fill_and_check(
        &self,
        stage: &Stage,
        file: File,
        blob: &BlobRef,
        layout: BlobLayout,
        body: ByteStream,
    ) -> Result<OfferOutcome, BlobError> {
        let blob_id = blob.blob_id;
        let file = stage::receive(file, body, layout.file_len(), blob_id).await?;
        let (keyring, probe, record) = (
            Arc::clone(&self.keyring),
            Arc::clone(&self.probe),
            blob.clone(),
        );
        let verdict = self
            .blocking(blob_id, move || {
                check_file(file, &keyring, probe, &record, layout)
            })
            .await?;
        if verdict != StoredCheck::Passed {
            return Ok(OfferOutcome::Rejected);
        }
        let installing = stage.clone();
        let _swap = self.swaps.lock().await;
        self.blocking(blob_id, move || {
            installing
                .install()
                .map_err(|error| io_error(error, blob_id))
        })
        .await?;
        self.clear_mark(blob_id).await?;
        Ok(OfferOutcome::Installed)
    }
}

/// A failure on a file of `blob_id`: an absent file is `BlobMissing`, a full volume `NoSpace`, anything else `Io`.
fn io_error(error: io::Error, blob_id: Uuid) -> BlobError {
    blob_error_from_io(error, blob_ids(blob_id))
}

#[async_trait]
impl contracts::StoredBlobs for FileStoredBlobs {
    async fn stored_len(&self, blob_id: Uuid) -> Result<u64, BlobError> {
        let path = blob_path(&self.root, blob_id);
        match tokio::fs::metadata(path).await {
            Ok(meta) => Ok(meta.len()),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                match self.moved_out(blob_id).await? {
                    Some((record, _)) => Ok(layout_of(&record)?.file_len()),
                    None => Err(BlobError::BlobMissing),
                }
            }
            Err(error) => Err(io_error(error, blob_id)),
        }
    }

    async fn open_stored(
        &self,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, BlobError> {
        let path = blob_path(&self.root, blob_id);
        let opened = self
            .blocking(blob_id, move || {
                let mut file = File::open(path).map_err(|error| io_error(error, blob_id))?;
                let stored = file
                    .metadata()
                    .map_err(|error| io_error(error, blob_id))?
                    .len();
                let (start, len) = match range {
                    None => (0, stored),
                    Some(ByteRange { start, end }) if start <= end && end < stored => {
                        (start, end - start + 1)
                    }
                    Some(_) => return Err(BlobError::RangeNotSatisfiable),
                };
                file.seek(SeekFrom::Start(start))
                    .map_err(|error| io_error(error, blob_id))?;
                Ok((file, len))
            })
            .await;
        let (file, len) = match opened {
            Err(BlobError::BlobMissing) => {
                return match self.moved_out(blob_id).await? {
                    Some((record, lent)) => {
                        relay::open(
                            (lent, Arc::clone(&self.relays)),
                            &self.keyring,
                            &record,
                            range,
                        )
                        .await
                    }
                    None => Err(BlobError::BlobMissing),
                };
            }
            opened => opened?,
        };
        Ok(Box::pin(StoredStream::new(file, len, blob_id)))
    }

    async fn check_held(&self, blob: &BlobRef) -> Result<StoredCheck, BlobError> {
        let layout = layout_of(blob)?;
        if !self.keyring.holds_key(blob.master_key_id) {
            return Ok(StoredCheck::KeyNotHeld);
        }
        self.check_held_file(blob, layout).await
    }

    async fn offer(
        &self,
        blob: &BlobRef,
        stored_len: u64,
        body: ByteStream,
    ) -> Result<OfferOutcome, BlobError> {
        let layout = layout_of(blob)?;
        if !self.keyring.holds_key(blob.master_key_id) {
            return Ok(OfferOutcome::KeyNotHeld);
        }
        match self.check_held_file(blob, layout).await {
            Ok(StoredCheck::Passed) => {
                self.clear_mark(blob.blob_id).await?;
                return Ok(OfferOutcome::KeptHeld);
            }
            Ok(StoredCheck::KeyNotHeld) => return Ok(OfferOutcome::KeyNotHeld),
            // A held file that fails its check, is absent or cannot be read (a bad sector) is replaced by a candidate
            // that passes the full check; a held key that does not open the record's wrapped key is an error.
            Ok(StoredCheck::Failed) | Err(BlobError::BlobMissing | BlobError::Io(_)) => {}
            Err(error) => return Err(error),
        }
        if stored_len != layout.file_len() {
            return Ok(OfferOutcome::Rejected);
        }
        self.admit(blob.blob_id, stored_len).await?;
        self.stage_and_install(blob, layout, body).await
    }

    async fn volume_usage(&self) -> Result<VolumeUsage, BlobError> {
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || usage::volume_usage(&root))
            .await
            .map_err(|_| blob_io_failure(ErrorKind::Other, BlobIds::default()))?
            .map_err(|error| blob_io_failure(error.kind(), BlobIds::default()))
    }

    async fn held_ids(&self, after: Option<Uuid>, limit: u32) -> Result<Vec<Uuid>, BlobError> {
        let root = self.root.clone();
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        tokio::task::spawn_blocking(move || held::held_ids(&root, after, limit))
            .await
            .map_err(|_| blob_io_failure(ErrorKind::Other, BlobIds::default()))?
            .map_err(|error| blob_io_failure(error.kind(), BlobIds::default()))
    }

    async fn remove_held(&self, blob_id: Uuid) -> Result<(), BlobError> {
        let root = self.root.clone();
        self.blocking(blob_id, move || {
            held::remove_held(&root, blob_id).map_err(|error| match error.kind() {
                ErrorKind::NotFound => BlobError::BlobMissing,
                kind => blob_io_failure(kind, blob_ids(blob_id)),
            })
        })
        .await
    }
}
