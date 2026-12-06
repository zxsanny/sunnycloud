//! One copy step's walk over the wanted list: what each listed file needs, the space rules, and the files handed to
//! the transfers.

use std::sync::Arc;

use contracts::{BlobError, CopyStepSummary, StoredCheck, VolumeUsage, WantedBlob};
use uuid::Uuid;

use super::engine::{Shared, StepError};
use super::record_repo::{self, Record};
use super::settings::CopySettings;
use super::transfer::{self, NotCounted, Planned};
use crate::fault;

enum Plan {
    /// Held already, no listed holder, or no record in the replica yet: nothing to do in this step.
    Skip,
    WaitingForKey,
    Fetch(Record),
}

/// The space the files planned in this step will take, against the volume's usage read at the step's first fetch. Files of
/// earlier pages count twice here although their staged bytes are gone: conservative, and the next step reads anew.
struct Room {
    usage: VolumeUsage,
    planned: u64,
}

impl Room {
    /// Plans `len` more bytes when the held copies stay within the space limit and the free space stays above the
    /// floor with room for the file twice (its staged bytes and the copy 04 installs).
    fn take(&mut self, len: u64, settings: &CopySettings) -> bool {
        let planned = self.planned.saturating_add(len);
        if let Some(limit) = settings.space_limit
            && self.usage.held_bytes.saturating_add(planned) > limit
        {
            return false;
        }
        if self.usage.free_bytes
            < planned
                .saturating_mul(2)
                .saturating_add(settings.free_floor)
        {
            return false;
        }
        self.planned = planned;
        true
    }
}

pub(super) struct Walk {
    shared: Arc<Shared>,
    limit: u32,
    after: Option<Uuid>,
    /// The file the last step held the cursor before (`Reached::held_back`): when it is not fetched again, the
    /// cursor moves past it, so one file that keeps failing never pins the walk.
    retried: Option<Uuid>,
}

/// Where a step got to.
pub(super) struct Reached {
    pub summary: CopyStepSummary,
    /// The next step continues after this blob id; `None` starts at the beginning of the list.
    pub cursor: Option<Uuid>,
    /// The file not fetched (cut, not available, failed) the cursor is held before, so the next step tries it first.
    pub held_back: Option<Uuid>,
}

impl Walk {
    pub fn new(
        shared: Arc<Shared>,
        limit: u32,
        after: Option<Uuid>,
        retried: Option<Uuid>,
    ) -> Self {
        Walk {
            shared,
            limit,
            after,
            retried,
        }
    }

    /// The step's report and where the next step continues. The walk ends after `limit` missing files (fetched, or
    /// left waiting for space), after `scan_budget` listed files, or at the end of the list, where the next step
    /// starts again from the beginning. The cursor never moves past the first file the step did not count: the first
    /// one the space rules left waiting, or the first one handed to the transfers that 04 refused for space or no
    /// holder delivered; the next step starts with it. A file held back once that fails again is passed over.
    /// When every file handed to the transfers failed at every holder in an unexpected way, the step fails.
    pub async fn run(self) -> Result<Reached, StepError> {
        let id = self.shared.data_server_id;
        let staging = self.shared.staging.clone();
        tokio::task::spawn_blocking(move || staging.create())
            .await
            .map_err(|error| {
                StepError::Unexpected(fault::caused("staging task failed", Some(id), error))
            })?
            .map_err(|error| {
                StepError::Unexpected(fault::caused("staging folder not made", Some(id), error))
            })?;
        let settings = self.shared.settings;
        let mut report = CopyStepSummary::default();
        let (mut handled, mut scanned) = (0_u32, 0_u32);
        let mut after = self.after;
        let mut full = false;
        // Where the next step continues: after the last file this step dealt with, until `frozen`.
        let mut resume = self.after;
        let mut frozen = false;
        // The cursor is held before a file the transfers did not count (the earliest one, so only once).
        let mut held_by_transfer = false;
        let mut held_back = None;
        let (mut attempted, mut broken, mut fault) = (0_u64, 0_u64, None);
        // Usage is read once per step (04 walks the volume for it); later pages add their files to `planned`.
        let mut room: Option<Room> = None;
        loop {
            let page = self
                .shared
                .ports
                .link
                .wanted(after, settings.page_size)
                .await
                .map_err(|error| StepError::from_link(error, id))?;
            let mut batch = Vec::new();
            // Each queued file with the cursor before it.
            let mut queued = Vec::new();
            let mut stopped = false;
            for item in page.items {
                if handled >= self.limit || scanned >= settings.scan_budget {
                    stopped = true;
                    break;
                }
                scanned += 1;
                let blob_id = item.blob_id;
                match self.plan(&item).await? {
                    Plan::Skip => {}
                    Plan::WaitingForKey => report.waiting_for_key += 1,
                    Plan::Fetch(record) => {
                        handled += 1;
                        if !full {
                            let room = match &mut room {
                                Some(room) => room,
                                None => room.insert(self.room().await?),
                            };
                            full = !room.take(item.stored_len, &settings);
                        }
                        if full {
                            report.waiting_for_space += 1;
                            frozen = true;
                            continue;
                        }
                        queued.push((blob_id, resume));
                        batch.push(Planned { item, record });
                    }
                }
                if !frozen {
                    resume = Some(blob_id);
                }
            }
            let fetched = transfer::run(&self.shared, batch).await?;
            report.verified += fetched.verified;
            report.rejected += fetched.rejected;
            report.waiting_for_key += fetched.waiting_for_key;
            report.waiting_for_space += fetched.refused_for_space;
            full |= fetched.refused_for_space > 0;
            (attempted, broken) = (attempted + fetched.attempted, broken + fetched.broken);
            fault = fault.or(fetched.fault);
            // This page's files come before any position the space rules froze in it, and after any file held back
            // in an earlier page.
            if !held_by_transfer
                && let Some((blob_id, before, why)) = queued.iter().find_map(|(blob_id, before)| {
                    let why = fetched
                        .not_counted
                        .iter()
                        .find(|(not_counted, _)| not_counted == blob_id)
                        .map(|(_, why)| *why)?;
                    let passed_over =
                        why == NotCounted::NotFetched && self.retried == Some(*blob_id);
                    (!passed_over).then_some((*blob_id, *before, why))
                })
            {
                (resume, frozen, held_by_transfer) = (before, true, true);
                held_back = (why == NotCounted::NotFetched).then_some(blob_id);
            }
            let end = page.next.is_none() && !stopped;
            if end || stopped || handled >= self.limit || scanned >= settings.scan_budget {
                if attempted > 0 && broken == attempted {
                    let fault =
                        fault.unwrap_or_else(|| fault::event("every copy holder failed", Some(id)));
                    return Err(StepError::Unexpected(fault));
                }
                report.stopped_full = full;
                let cursor = if end && !frozen { None } else { resume };
                return Ok(Reached {
                    summary: report,
                    cursor,
                    held_back,
                });
            }
            after = page.next;
        }
    }

    async fn plan(&self, item: &WantedBlob) -> Result<Plan, StepError> {
        let id = self.shared.data_server_id;
        let stored = &self.shared.ports.stored;
        if item.holders.is_empty() {
            return Ok(Plan::Skip);
        }
        match stored.stored_len(item.blob_id).await {
            Ok(_) => return Ok(Plan::Skip),
            Err(BlobError::BlobMissing) => {}
            Err(error) => return Err(unexpected("held file not read", id, error)),
        }
        let record = record_repo::record(&self.shared.ports.replica, item.blob_id)
            .await
            .map_err(|error| {
                let error = match error {
                    sc_db::RunError::Closure(error) | sc_db::RunError::Db(error) => error,
                };
                unexpected("record not read", id, error)
            })?;
        let Some(record) = record else {
            return Ok(Plan::Skip);
        };
        // 04 looks the key id up before it reads any file, so for an absent file this answers "key not held" or
        // "missing" without fetching anything (D22).
        match stored.check_held(&record.blob).await {
            Ok(StoredCheck::KeyNotHeld) => Ok(Plan::WaitingForKey),
            Ok(StoredCheck::Passed) => Ok(Plan::Skip),
            Ok(StoredCheck::Failed) | Err(BlobError::BlobMissing) => Ok(Plan::Fetch(record)),
            Err(error) => Err(unexpected("key check failed", id, error)),
        }
    }

    async fn room(&self) -> Result<Room, StepError> {
        let usage = self
            .shared
            .ports
            .space
            .usage()
            .await
            .map_err(StepError::Unexpected)?;
        Ok(Room { usage, planned: 0 })
    }
}

fn unexpected<E>(what: &'static str, data_server_id: Uuid, error: E) -> StepError
where
    E: std::error::Error + Send + Sync + 'static,
{
    StepError::Unexpected(fault::caused(what, Some(data_server_id), error))
}
