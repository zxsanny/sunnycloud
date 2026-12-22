//! `MovedFiles` (AZ-4746): how a file leaves this disk once computers of two people hold it, and what makes that safe
//! against a stop at any point. The mark is committed first and the file deleted after it, so a file without a mark is
//! never deleted here, and a file that is still there although marked is simply back: the mark goes, the file stays.

pub(crate) mod moved_repo;

use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

use contracts::{
    BlobError, BlobRegistryError, CopyCheck, LentReader, MainRoom, MovedFiles, async_trait,
};
use sc_clock::Timestamp;
use sc_db::{Db, DbTx};
use sc_observability::log_error;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::error::{
    BlobIds, blob_error_from_db, blob_error_from_io, blob_io_failure, db_fault, io_fault,
};
use crate::keyring::MasterKeyring;
use crate::path::blob_path;
use crate::reader::file::blob_ids;
use crate::reader::lent::LentFile;
use crate::shared_space::BlobVolumeSpace;
use crate::stored::held::remove_held;
use crate::stored::layout_of;

const PAGE: i64 = 1000;
const CHECKED_CHUNKS: usize = 8;

pub struct MovedOutFiles {
    root: PathBuf,
    db: Db,
    space: Arc<BlobVolumeSpace>,
    /// Shared with the port that installs files: a file coming back and its deletion never interleave.
    swaps: Arc<Mutex<()>>,
    keyring: Arc<MasterKeyring>,
    lent: Option<Arc<dyn LentReader>>,
}

impl MovedOutFiles {
    pub(crate) fn new(
        root: PathBuf,
        db: Db,
        space: Arc<BlobVolumeSpace>,
        swaps: Arc<Mutex<()>>,
        (keyring, lent): (Arc<MasterKeyring>, Option<Arc<dyn LentReader>>),
    ) -> Self {
        MovedOutFiles {
            root,
            db,
            space,
            swaps,
            keyring,
            lent,
        }
    }

    /// Takes the mark back when the file is still here. `true` when it was.
    async fn take_back(&self, blob_id: Uuid) -> Result<bool, BlobError> {
        let present = tokio::fs::try_exists(blob_path(&self.root, blob_id))
            .await
            .map_err(|error| BlobError::Io(io_fault(&error, blob_ids(blob_id))))?;
        if present {
            moved_repo::unmark(&self.db, blob_id)
                .await
                .map_err(|error| blob_error_from_db(error, blob_ids(blob_id)))?;
        }
        Ok(present)
    }
}

#[async_trait]
impl MovedFiles for MovedOutFiles {
    async fn room(&self) -> Result<MainRoom, BlobError> {
        let space = Arc::clone(&self.space);
        tokio::task::spawn_blocking(move || {
            space.refresh();
            Ok(MainRoom {
                total: space.total()?,
                free: space.room()?,
            })
        })
        .await
        .map_err(|_| blob_io_failure(ErrorKind::Other, BlobIds::default()))?
        .map_err(|error| blob_error_from_io(error, BlobIds::default()))
    }

    async fn mark_in_tx(
        &self,
        tx: &mut DbTx,
        blob_id: Uuid,
        now: Timestamp,
    ) -> Result<bool, BlobRegistryError> {
        moved_repo::mark(tx, blob_id, now.as_unix_micros())
            .await
            .map_err(|error| BlobRegistryError::Unexpected(db_fault(error, blob_ids(blob_id))))
    }

    async fn drop_file(&self, blob_id: Uuid) -> Result<(), BlobError> {
        let _swap = self.swaps.lock().await;
        let marked = moved_repo::is_marked(&self.db, blob_id)
            .await
            .map_err(|error| blob_error_from_db(error, blob_ids(blob_id)))?;
        if !marked {
            return Ok(());
        }
        let root = self.root.clone();
        let removed = tokio::task::spawn_blocking(move || remove_held(&root, blob_id))
            .await
            .map_err(|_| blob_io_failure(ErrorKind::Other, blob_ids(blob_id)))?;
        match removed {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => {
                self.take_back(blob_id).await?;
                Err(blob_error_from_io(error, blob_ids(blob_id)))
            }
        }
    }

    async fn check_copy(&self, blob_id: Uuid, machine_id: Uuid) -> Result<CopyCheck, BlobError> {
        let Some(lent) = &self.lent else {
            return Ok(CopyCheck::Unreachable);
        };
        let record = moved_repo::record(&self.db, blob_id)
            .await
            .map_err(|error| blob_error_from_db(error, blob_ids(blob_id)))?;
        let (blob, _) = record.ok_or(BlobError::BlobMissing)?;
        let layout = layout_of(&blob)?;
        let key_material = (blob.wrapped_key.as_slice(), blob.master_key_id);
        for _ in 0..CHECKED_CHUNKS {
            let random = getrandom::u64()
                .map_err(|_| blob_io_failure(ErrorKind::Other, blob_ids(blob_id)))?;
            let index = random % layout.chunk_count();
            let file = LentFile {
                lent: Arc::clone(lent),
                blob_id,
                layout,
                last_chunk: index,
            };
            match file
                .proves(machine_id, &self.keyring, key_material, index)
                .await
            {
                Ok(true) => {}
                Ok(false) => return Ok(CopyCheck::Wrong),
                Err(BlobError::HoldersOffline) => return Ok(CopyCheck::Unreachable),
                Err(error) => return Err(error),
            }
        }
        Ok(CopyCheck::Right)
    }

    async fn mark_absent(&self, ids: &[Uuid], now: Timestamp) -> Result<u64, BlobError> {
        let (root, wanted) = (self.root.clone(), ids.to_vec());
        let absent = tokio::task::spawn_blocking(move || {
            // Without its folder nothing can be said about any file.
            std::fs::read_dir(&root)?;
            let mut absent = Vec::new();
            for id in wanted {
                if !blob_path(&root, id).try_exists()? {
                    absent.push(id);
                }
            }
            Ok(absent)
        })
        .await
        .map_err(|_| blob_io_failure(ErrorKind::Other, BlobIds::default()))?
        .map_err(|error| blob_error_from_io(error, BlobIds::default()))?;
        if absent.is_empty() {
            return Ok(0);
        }
        let marked = moved_repo::mark_absent(&self.db, &absent, now.as_unix_micros())
            .await
            .map_err(|error| blob_error_from_db(error, BlobIds::default()))?;
        if marked > 0 {
            log_error!(
                "files are missing on the main disk; they are asked back from lent computers",
                err_code = "blobs_absent"
            );
        }
        Ok(marked)
    }

    async fn fits_back(&self, stored_len: u64) -> Result<bool, BlobError> {
        let space = Arc::clone(&self.space);
        let above_floor = tokio::task::spawn_blocking(move || space.above_floor())
            .await
            .map_err(|_| blob_io_failure(ErrorKind::Other, BlobIds::default()))?
            .map_err(|error| blob_error_from_io(error, BlobIds::default()))?;
        Ok(above_floor >= stored_len.saturating_mul(2))
    }

    fn connected(&self) -> Vec<Uuid> {
        self.lent
            .as_ref()
            .map(|lent| lent.connected())
            .unwrap_or_default()
    }

    async fn settle(&self) -> Result<u64, BlobError> {
        let mut after = None;
        let mut back = 0;
        loop {
            let page = moved_repo::marked_page(&self.db, after, PAGE)
                .await
                .map_err(|error| blob_error_from_db(error, BlobIds::default()))?;
            for id in &page {
                let _swap = self.swaps.lock().await;
                back += u64::from(self.take_back(*id).await?);
            }
            let full = i64::try_from(page.len()).is_ok_and(|len| len >= PAGE);
            after = page.last().copied().filter(|_| full);
            if after.is_none() {
                return Ok(back);
            }
        }
    }
}
