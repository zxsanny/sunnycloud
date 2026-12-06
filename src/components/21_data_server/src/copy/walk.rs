//! One copy step's walk over the wanted list: what each listed file needs, the space rules, and the files handed to
//! the transfers.

use std::sync::Arc;

use contracts::{BlobError, BlobRef, CopyStepSummary, StoredCheck, VolumeUsage, WantedBlob};
use uuid::Uuid;

use super::engine::{Shared, StepError};
use super::record_repo;
use super::settings::CopySettings;
use super::transfer::{self, Planned};
use crate::fault;

enum Plan {
    /// Held already, no listed holder, or no record in the replica yet: nothing to do in this step.
    Skip,
    WaitingForKey,
    Fetch(BlobRef),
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
}

impl Walk {
    pub fn new(shared: Arc<Shared>, limit: u32, after: Option<Uuid>) -> Self {
        Walk {
            shared,
            limit,
            after,
        }
    }

    /// The step's report and where the next step continues. The walk ends after `limit` missing files (fetched, or
    /// left waiting for space) or at the end of the list, where the next step starts again from the beginning. Once
    /// the space rules stop it, the position stays before the first file left waiting, so copying resumes there.
    pub async fn run(self) -> Result<(CopyStepSummary, Option<Uuid>), StepError> {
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
        let mut handled: u32 = 0;
        let mut after = self.after;
        let mut full = false;
        // Where the next step continues: after the last file this step dealt with, frozen at the first one the space
        // rules left waiting.
        let mut resume = self.after;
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
            let mut stopped = false;
            for item in page.items {
                if handled >= self.limit {
                    stopped = true;
                    break;
                }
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
                            continue;
                        }
                        let blob_id = item.blob_id;
                        batch.push(Planned { item, record });
                        resume = Some(blob_id);
                        continue;
                    }
                }
                if !full {
                    resume = Some(item.blob_id);
                }
            }
            let fetched = transfer::run(&self.shared, batch).await?;
            report.verified += fetched.verified;
            report.rejected += fetched.rejected;
            report.waiting_for_key += fetched.waiting_for_key;
            report.waiting_for_space += fetched.refused_for_space;
            full |= fetched.refused_for_space > 0;
            let end = page.next.is_none() && !stopped;
            if end || handled >= self.limit {
                report.stopped_full = full;
                let cursor = if end && !full { None } else { resume };
                return Ok((report, cursor));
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
        match stored.check_held(&record).await {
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
