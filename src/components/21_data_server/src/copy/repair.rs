//! The repair step (AZ-4515): the main server's repair needs are paged through the link, and every file this data
//! server holds whose copy passes its own check against the replica's record is offered as a repair, exactly as
//! stored. A copy whose key this server does not hold is never offered (AC-7); a damaged or absent copy is not
//! offered either (the self-check and the copy step deal with it). The main server decides: `Repaired` counts,
//! `KeptHeld` and `Rejected` change nothing here, `NotEligible` (already repaired, not damaged, in motion) counts as
//! not repaired.

use contracts::{
    BlobError, ByteRange, ByteStream, PieceOutcome, RepairNeed, RepairOutcome, RepairStepSummary,
    StoredCheck, async_trait,
};
use sc_observability::log_warn;
use uuid::Uuid;

use super::engine::{Shared, StepError};
use super::link::LinkError;
use super::record_repo;
use super::send::{Offering, send};
use crate::fault;

/// Where a repair step got to.
pub(super) struct Reached {
    pub summary: RepairStepSummary,
    /// The next step continues after this id; `None` starts at the beginning of the needs.
    pub cursor: Option<Uuid>,
}

/// Up to `limit` offers, at most `scan_budget` listed needs, from `after`.
pub(super) async fn run(
    shared: &Shared,
    limit: u32,
    after: Option<Uuid>,
) -> Result<Reached, StepError> {
    let (id, settings) = (shared.data_server_id, shared.settings);
    let mut summary = RepairStepSummary::default();
    let mut scanned = 0_u32;
    let mut cursor = after;
    loop {
        let page = shared
            .ports
            .link
            .repair_needs(cursor, settings.page_size)
            .await
            .map_err(|error| StepError::from_link("repair needs not read", error, id))?;
        for need in &page.items {
            if summary.offered >= u64::from(limit) || scanned >= settings.scan_budget {
                return Ok(Reached { summary, cursor });
            }
            scanned += 1;
            offer(shared, need, &mut summary).await?;
            cursor = Some(need.blob_id);
        }
        match page.next {
            Some(next) if !page.items.is_empty() => cursor = Some(next),
            _ => {
                return Ok(Reached {
                    summary,
                    cursor: None,
                });
            }
        }
    }
}

/// Offers this server's copy of `need` when it holds one that passes its check, in pieces of `piece_size`.
async fn offer(
    shared: &Shared,
    need: &RepairNeed,
    summary: &mut RepairStepSummary,
) -> Result<(), StepError> {
    let (id, blob_id) = (shared.data_server_id, need.blob_id);
    let Some(stored_len) = verified_len(shared, blob_id).await? else {
        return Ok(());
    };
    summary.offered += 1;
    let copy = HeldCopy {
        shared,
        blob_id,
        stored_len,
    };
    match send(&copy, stored_len, shared.settings.piece_size).await {
        Ok(Some(RepairOutcome::Repaired)) => summary.repaired += 1,
        Ok(Some(RepairOutcome::KeptHeld) | None) | Err(LinkError::NotEligible) => {}
        Ok(Some(RepairOutcome::Rejected)) => {
            log_warn!(
                "repair offer rejected",
                err = &*fault::blob_event("repair offer rejected", id, blob_id)
            );
        }
        Err(error @ (LinkError::Unreachable | LinkError::Refused)) => {
            return Err(StepError::from_link("repair not offered", error, id));
        }
        // One file the main server failed on does not stop the others; the next pass offers it again.
        Err(error) => {
            let fault = fault::caused("repair offer failed", Some(id), error);
            log_warn!("repair offer failed", err = &*fault);
        }
    }
    Ok(())
}

/// This server's copy as [`send`] offers it. `Ok(None)` of the whole offer: the copy is gone from the volume.
struct HeldCopy<'a> {
    shared: &'a Shared,
    blob_id: Uuid,
    stored_len: u64,
}

#[async_trait]
impl Offering for HeldCopy<'_> {
    async fn open(&self, range: ByteRange) -> Result<Option<ByteStream>, LinkError> {
        let stored = &self.shared.ports.stored;
        match stored.open_stored(self.blob_id, Some(range)).await {
            Ok(body) => Ok(Some(body)),
            Err(BlobError::BlobMissing) => Ok(None),
            Err(error) => Err(LinkError::Unexpected(fault::caused(
                "held copy not opened",
                Some(self.shared.data_server_id),
                error,
            ))),
        }
    }

    async fn piece(&self, offset: u64, body: ByteStream) -> Result<PieceOutcome, LinkError> {
        let link = &self.shared.ports.link;
        link.offer_repair_piece(self.blob_id, self.stored_len, offset, body)
            .await
    }
}

/// The stored length of this server's copy of `blob_id` when it holds one that passes its check against the record
/// the replica keeps; `None` when absent, not kept, under a key not held, damaged or unreadable.
async fn verified_len(shared: &Shared, blob_id: Uuid) -> Result<Option<u64>, StepError> {
    let (id, stored) = (shared.data_server_id, &shared.ports.stored);
    let stored_len = match stored.stored_len(blob_id).await {
        Ok(len) => len,
        Err(BlobError::BlobMissing) => return Ok(None),
        Err(error) => return Err(unexpected("held file not read", id, error)),
    };
    let record = record_repo::kept_record(&shared.ports.replica, blob_id)
        .await
        .map_err(|error| {
            let error = match error {
                sc_db::RunError::Closure(error) | sc_db::RunError::Db(error) => error,
            };
            unexpected("record not read", id, error)
        })?;
    let Some(record) = record else {
        return Ok(None);
    };
    match stored.check_held(&record.blob).await {
        Ok(StoredCheck::Passed) => Ok(Some(stored_len)),
        Ok(StoredCheck::KeyNotHeld | StoredCheck::Failed)
        | Err(BlobError::BlobMissing | BlobError::Io(_)) => Ok(None),
        Err(error) => Err(unexpected("held copy not checked", id, error)),
    }
}

fn unexpected<E>(what: &'static str, data_server_id: Uuid, error: E) -> StepError
where
    E: std::error::Error + Send + Sync + 'static,
{
    StepError::Unexpected(fault::caused(what, Some(data_server_id), error))
}
