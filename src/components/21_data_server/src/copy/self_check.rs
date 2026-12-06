//! The self-check (AZ-4515): the held copies are walked in id order (04's `held_ids`) from where the last step
//! stopped, at most `limit` copies and `check_budget` stored bytes per step (at least one copy), so it is paced like
//! 04's scrub. Each copy is checked against the record the replica keeps (committed, or retained after a replacement
//! or a deletion; no record, or a file being collected: passed over, the removals deal with it):
//! - `Passed`: checked;
//! - `KeyNotHeld`: waiting for key, nothing else: not damage, not removed, not fetched (AC-7);
//! - `Failed` (or unreadable): damaged. It is fetched again from the holders the main server's wanted list names for
//!   it, through the copy engine's own transfers, so it counts again only after 04's `offer` installed a passing
//!   candidate (04 replaces the held copy only then). With no listed holder (the main server's file is damaged too),
//!   or no holder delivering, the copy stays as it is and is logged with its ids (AC-3); nothing is deleted.
//!
//! A copy that is gone is not the self-check's: the copy step finds it missing and fetches it again.

use std::sync::Arc;

use contracts::{BlobError, Fault, SelfCheckSummary, StoredCheck, WantedBlob};
use sc_observability::log_warn;
use uuid::Uuid;

use super::engine::{Halt, Shared, StepError};
use super::link::LinkError;
use super::record_repo::{self, Record};
use super::transfer::{self, Planned};
use crate::fault;

/// Where a self-check step got to.
pub(super) struct Checked {
    pub summary: SelfCheckSummary,
    /// The next step continues after this held id; `None` starts at the first.
    pub cursor: Option<Uuid>,
    /// The main server stopped answering while a damaged copy was fetched again: the engine pauses.
    pub halt: Option<Halt>,
    /// The main server answered in this step: the engine's pause ends.
    pub reached_main: bool,
}

/// `may_fetch` is false while the engine's pause is in force: the copies are checked, the damaged ones wait.
pub(super) async fn run(
    shared: &Arc<Shared>,
    limit: u32,
    after: Option<Uuid>,
    may_fetch: bool,
) -> Result<Checked, Fault> {
    let (id, settings) = (shared.data_server_id, shared.settings);
    let stored = &shared.ports.stored;
    let mut summary = SelfCheckSummary::default();
    let mut cursor = after;
    let (mut looked, mut bytes) = (0_u32, 0_u64);
    let mut damaged = Vec::new();
    'walk: loop {
        let ask = settings.page_size.min(limit - looked);
        if ask == 0 {
            break;
        }
        let page = stored
            .held_ids(cursor, ask)
            .await
            .map_err(|error| fault::caused("held copies not listed", Some(id), error))?;
        // `ask` is at most `u32::MAX`, so the page length fits.
        let short = (page.len() as u32) < ask;
        for blob_id in page {
            let len = match stored.stored_len(blob_id).await {
                Ok(len) => len,
                Err(BlobError::BlobMissing) => {
                    cursor = Some(blob_id);
                    continue;
                }
                Err(error) => return Err(fault::caused("held file not read", Some(id), error)),
            };
            if looked > 0 && bytes.saturating_add(len) > settings.check_budget {
                break 'walk;
            }
            looked += 1;
            cursor = Some(blob_id);
            let record = record_repo::kept_record(&shared.ports.replica, blob_id)
                .await
                .map_err(|error| {
                    let error = match error {
                        sc_db::RunError::Closure(error) | sc_db::RunError::Db(error) => error,
                    };
                    fault::caused("record not read", Some(id), error)
                })?;
            let Some(record) = record else {
                continue;
            };
            match stored.check_held(&record.blob).await {
                Ok(StoredCheck::Passed) => {
                    summary.checked += 1;
                    bytes = bytes.saturating_add(len);
                }
                Ok(StoredCheck::KeyNotHeld) => summary.waiting_for_key += 1,
                Ok(StoredCheck::Failed) | Err(BlobError::Io(_)) => {
                    summary.checked += 1;
                    summary.damaged += 1;
                    bytes = bytes.saturating_add(len);
                    log_warn!(
                        "copy damaged",
                        err = &*fault::blob_event("copy damaged", id, blob_id)
                    );
                    damaged.push(record);
                }
                Err(BlobError::BlobMissing) => {}
                Err(error) => return Err(fault::caused("held copy not checked", Some(id), error)),
            }
        }
        if short {
            cursor = None;
            break;
        }
    }
    let mut checked = Checked {
        summary,
        cursor,
        halt: None,
        reached_main: false,
    };
    if !damaged.is_empty() {
        shared.create_staging().await?;
    }
    for record in damaged {
        let blob_id = record.blob.blob_id;
        let repaired =
            may_fetch && checked.halt.is_none() && refetch(shared, record, &mut checked).await?;
        if repaired {
            checked.summary.refetched += 1;
        } else {
            log_warn!(
                "damaged copy not repaired",
                err = &*fault::blob_event("damaged copy not repaired", id, blob_id)
            );
        }
    }
    Ok(checked)
}

/// Fetches the damaged copy of `record`'s file again from its listed holders; true once 04 installed a passing copy
/// (or found the held one passing after all).
async fn refetch(
    shared: &Arc<Shared>,
    record: Record,
    checked: &mut Checked,
) -> Result<bool, Fault> {
    let id = shared.data_server_id;
    let item = match listed(shared, record.blob.blob_id).await {
        Ok(item) => item,
        Err(LinkError::Unreachable) => {
            checked.halt = Some(Halt::Unreachable);
            return Ok(false);
        }
        Err(LinkError::Refused) => {
            checked.halt = Some(Halt::Refused);
            return Ok(false);
        }
        Err(error) => {
            let fault = fault::caused("wanted list not read", Some(id), error);
            log_warn!("wanted list not read", err = &*fault);
            return Ok(false);
        }
    };
    checked.reached_main = true;
    let Some(item) = item.filter(|item| !item.holders.is_empty()) else {
        return Ok(false);
    };
    match transfer::run(shared, vec![Planned { item, record }]).await {
        Ok(fetched) => Ok(fetched.verified > 0),
        Err(StepError::Halt(halt)) => {
            checked.halt = Some(halt);
            Ok(false)
        }
        Err(StepError::Unexpected(fault)) => Err(fault),
    }
}

/// The main server's wanted entry of `blob_id` (its stored length and listed holders): the first wanted file after
/// the id just below it. `None` when the main server no longer lists the file.
async fn listed(shared: &Shared, blob_id: Uuid) -> Result<Option<WantedBlob>, LinkError> {
    let after = blob_id.as_u128().checked_sub(1).map(Uuid::from_u128);
    let page = shared.ports.link.wanted(after, 1).await?;
    Ok(page.items.into_iter().find(|item| item.blob_id == blob_id))
}
