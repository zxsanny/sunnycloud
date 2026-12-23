//! Reading files that exist only on lent computers (AZ-4748): [`LentReadingHub`] holds the connections the computers opened,
//! [`MainLentReader`] says who has a file and asks for its pieces. The bytes are checked by whoever asked (04), because only
//! the main server's keys can tell.

pub(crate) mod frames;
mod hub;
mod repo;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bytes::Bytes;
use contracts::{EpochAdmin, LentReadError, LentReader, async_trait};
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

use crate::fault;
pub use hub::LentReadingHub;

pub struct MainLentReader {
    db: Db,
    epoch: Arc<dyn EpochAdmin>,
    hub: Arc<LentReadingHub>,
}

impl MainLentReader {
    pub fn new(db: Db, epoch: Arc<dyn EpochAdmin>, hub: Arc<LentReadingHub>) -> Self {
        MainLentReader { db, epoch, hub }
    }
}

fn failed(what: &'static str, error: RunError<DbError>) -> LentReadError {
    let error = match error {
        RunError::Closure(error) | RunError::Db(error) => error,
    };
    LentReadError::Unexpected(fault::caused(what, None, error))
}

#[async_trait]
impl LentReader for MainLentReader {
    fn connected(&self) -> Vec<Uuid> {
        self.hub.connected()
    }

    async fn holders(&self, blob_id: Uuid) -> Result<Vec<Uuid>, LentReadError> {
        let connected = self.hub.connected();
        if connected.is_empty() {
            return Ok(connected);
        }
        let status = self.epoch.marker_status().await.map_err(|error| {
            LentReadError::Unexpected(fault::caused("database epoch not read", None, error))
        })?;
        repo::holders(&self.db, blob_id, &connected, status.db_epoch)
            .await
            .map_err(|error| failed("holders of a moved file not read", error))
    }

    async fn read(
        &self,
        machine_id: Uuid,
        blob_id: Uuid,
        offset: u64,
        len: u32,
    ) -> Result<Bytes, LentReadError> {
        self.hub.read(machine_id, blob_id, offset, len).await
    }

    async fn wrong_copy(&self, machine_id: Uuid, blob_id: Uuid) -> Result<(), LentReadError> {
        repo::end_proof(&self.db, machine_id, blob_id)
            .await
            .map_err(|error| failed("a wrong copy not recorded", error))
    }
}
