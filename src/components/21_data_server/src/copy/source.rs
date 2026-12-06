//! `MainCopySource`: the main server's `CopySource`. The wanted list is read in one system-scope statement per page,
//! each file's stored length from 04 (`stored_len`); a file the main server cannot hand out (its file absent, or
//! marked unavailable as damaged or missing) is listed with no holder (and length 0 when absent). The stored bytes come from 04's `StoredBlobs` exactly as stored (encrypted), after one statement checks that this
//! data server may have them. An unknown, waiting or revoked data server gets an empty last page (no information,
//! never a removal) and `NotAvailable` for every file; the route authenticates it first (AZ-4516). The repair needs
//! (AZ-4515) are the committed files marked unavailable, one system-scope statement per page.

use std::sync::Arc;

use contracts::{
    BlobError, ByteRange, ByteStream, CopySource, CopySourceError, Holder, RepairNeed, RepairPage,
    StoredBlobs, WantedBlob, WantedPage, async_trait,
};
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

use super::source_repo;
use crate::fault;

/// A page holds at most this many files, whatever the caller asks.
pub const MAX_WANTED_PAGE: u32 = 1000;

pub struct MainCopySource {
    db: Db,
    stored: Arc<dyn StoredBlobs>,
}

impl MainCopySource {
    /// `stored` is the main server's own volume (04's `FileStoredBlobs` with its unavailable marks).
    pub fn new(db: Db, stored: Arc<dyn StoredBlobs>) -> Self {
        MainCopySource { db, stored }
    }
}

#[async_trait]
impl CopySource for MainCopySource {
    async fn wanted(
        &self,
        data_server_id: Uuid,
        after: Option<Uuid>,
        limit: u32,
    ) -> Result<WantedPage, CopySourceError> {
        let limit = limit.clamp(1, MAX_WANTED_PAGE);
        let rows = source_repo::wanted(&self.db, data_server_id, after, i64::from(limit))
            .await
            .map_err(|error| db_failure("wanted list not read", data_server_id, error))?;
        let full_page = rows.len() == limit as usize;
        let mut items = Vec::with_capacity(rows.len());
        for (blob_id, master_key_id, main_holds) in rows {
            // The stored length is the file's own (header and tags included), as 04 lays it out on this volume.
            let (stored_len, main_holds) = match self.stored.stored_len(blob_id).await {
                Ok(len) => (len, main_holds),
                Err(BlobError::BlobMissing) => (0, false),
                Err(error) => {
                    return Err(CopySourceError::Unexpected(fault::caused(
                        "stored length not read",
                        Some(data_server_id),
                        error,
                    )));
                }
            };
            let holders = if main_holds {
                vec![Holder::Main]
            } else {
                Vec::new()
            };
            items.push(WantedBlob {
                blob_id,
                stored_len,
                master_key_id,
                holders,
            });
        }
        let next = if full_page {
            items.last().map(|item| item.blob_id)
        } else {
            None
        };
        Ok(WantedPage { items, next })
    }

    async fn open_stored(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, CopySourceError> {
        let allowed = source_repo::may_hand_out(&self.db, data_server_id, blob_id)
            .await
            .map_err(|error| db_failure("hand-out check failed", data_server_id, error))?;
        if !allowed {
            return Err(CopySourceError::NotAvailable);
        }
        self.stored
            .open_stored(blob_id, range)
            .await
            .map_err(|error| match error {
                BlobError::BlobMissing => CopySourceError::NotAvailable,
                BlobError::RangeNotSatisfiable => CopySourceError::RangeNotSatisfiable,
                other => CopySourceError::Unexpected(fault::caused(
                    "stored file not opened",
                    Some(data_server_id),
                    other,
                )),
            })
    }

    async fn needs_repair(
        &self,
        data_server_id: Uuid,
        after: Option<Uuid>,
        limit: u32,
    ) -> Result<RepairPage, CopySourceError> {
        let limit = limit.clamp(1, MAX_WANTED_PAGE);
        let rows = source_repo::needs(&self.db, data_server_id, after, i64::from(limit))
            .await
            .map_err(|error| db_failure("repair needs not read", data_server_id, error))?;
        let next = if rows.len() == limit as usize {
            rows.last().map(|(blob_id, _)| *blob_id)
        } else {
            None
        };
        let items = rows
            .into_iter()
            .map(|(blob_id, master_key_id)| RepairNeed {
                blob_id,
                master_key_id,
            })
            .collect();
        Ok(RepairPage { items, next })
    }
}

pub(super) fn db_failure(
    what: &'static str,
    data_server_id: Uuid,
    error: RunError<DbError>,
) -> CopySourceError {
    let error = match error {
        RunError::Closure(error) | RunError::Db(error) => error,
    };
    CopySourceError::Unexpected(fault::caused(what, Some(data_server_id), error))
}
