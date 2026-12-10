use std::sync::Arc;

use sync_core::{BatchRecord, CheckpointStore, StoreError, UploadCheckpoint};
use uuid::Uuid;

use super::path_key::path_key;
use super::repo::checkpoints;
use super::store::is_case_insensitive;
use super::{IndexError, LocalIndexStore};

/// The resume state of one pair's uploads, as sync-core sees it. `local_key` is the path relative to the pair
/// root, so a pair never meets the batches or checkpoints of another one.
#[derive(Clone)]
pub struct PairCheckpoints {
    index: Arc<LocalIndexStore>,
    pair_id: i64,
}

impl PairCheckpoints {
    pub fn new(index: Arc<LocalIndexStore>, pair_id: i64) -> Self {
        Self { index, pair_id }
    }
}

impl CheckpointStore for PairCheckpoints {
    fn load(&self, local_key: &str) -> Result<Option<UploadCheckpoint>, StoreError> {
        self.index
            .read(|conn| {
                let key = path_key(local_key, is_case_insensitive(conn, self.pair_id)?)?;
                Ok(checkpoints::load(conn, self.pair_id, &key)?)
            })
            .map_err(failed)
    }

    fn save(&self, local_key: &str, checkpoint: UploadCheckpoint) -> Result<(), StoreError> {
        self.index
            .write(|conn| {
                let key = path_key(local_key, is_case_insensitive(conn, self.pair_id)?)?;
                Ok(checkpoints::save(conn, self.pair_id, &key, &checkpoint)?)
            })
            .map_err(failed)
    }

    /// Does nothing: sync-core calls this before its result reaches the daemon.
    /// [`LocalIndexStore::finish_upload`] ends the checkpoint with the result.
    fn clear(&self, _local_key: &str) -> Result<(), StoreError> {
        Ok(())
    }

    fn save_batch(&self, record: BatchRecord) -> Result<(), StoreError> {
        self.index
            .write(|conn| Ok(checkpoints::save_batch(conn, self.pair_id, &record)?))
            .map_err(failed)
    }

    fn load_batches(&self) -> Result<Vec<BatchRecord>, StoreError> {
        self.index
            .read(|conn| Ok(checkpoints::load_batches(conn, self.pair_id)?))
            .map_err(failed)
    }

    fn clear_batch(&self, commit_id: Uuid) -> Result<(), StoreError> {
        self.index
            .write(|conn| Ok(checkpoints::clear_batch(conn, commit_id)?))
            .map_err(failed)
    }
}

/// The trait's error carries no detail, so the cause is logged here.
fn failed(error: IndexError) -> StoreError {
    tracing::error!(%error, "local index checkpoint operation failed");
    StoreError
}
