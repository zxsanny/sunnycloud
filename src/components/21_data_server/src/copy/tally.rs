//! The tally (AZ-4520 AC-1): what this data server still misses, counted over the whole wanted list in steps of at
//! most `scan_budget` listed files with its own position, apart from the copy walk (which stops at its `limit` or a
//! full volume and would never finish a pass then). A listed file is judged as the copy walk judges it (`walk::plan`):
//! held, waiting for key, or missing; a file whose record the replica lacks yet is left to the database lag. The
//! figures are published when a pass reaches the end of the list, with the time that pass started: they were true
//! then.

use contracts::WantedBlob;
use sc_clock::Timestamp;
use uuid::Uuid;

use super::engine::{Shared, StepError};
use super::walk::{self, Plan};

/// One finished pass over the wanted list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CopyTally {
    pub files_missing: u64,
    pub bytes_missing: u64,
    pub waiting_for_key: u64,
    /// When the main server recorded the oldest missing file, on its clock.
    pub oldest_missing: Option<Timestamp>,
    /// When the pass started, on this data server's clock: the figures were true from then on.
    pub as_of: Option<Timestamp>,
}

impl CopyTally {
    fn add(&mut self, item: &WantedBlob, plan: &Plan) {
        match plan {
            Plan::Skip => {}
            Plan::WaitingForKey => self.waiting_for_key += 1,
            Plan::Fetch(record) => {
                self.files_missing += 1;
                self.bytes_missing = self.bytes_missing.saturating_add(item.stored_len);
                self.oldest_missing = Some(
                    self.oldest_missing
                        .map_or(record.created_at, |oldest| oldest.min(record.created_at)),
                );
            }
        }
    }
}

/// A pass in progress.
#[derive(Debug, Default)]
pub(super) struct TallyState {
    pub cursor: Option<Uuid>,
    pub running: CopyTally,
    pub done: Option<CopyTally>,
}

/// One step of the pass; a step at the start of a pass stamps it with `now`.
pub(super) async fn run(
    shared: &Shared,
    state: &mut TallyState,
    now: Timestamp,
) -> Result<(), StepError> {
    if state.cursor.is_none() {
        state.running = CopyTally {
            as_of: Some(now),
            ..CopyTally::default()
        };
    }
    let settings = shared.settings;
    let mut scanned = 0_u32;
    let mut after = state.cursor;
    loop {
        let page = shared
            .ports
            .link
            .wanted(after, settings.page_size)
            .await
            .map_err(|error| {
                StepError::from_link("wanted list not read", error, shared.data_server_id)
            })?;
        for item in &page.items {
            if scanned >= settings.scan_budget {
                state.cursor = after;
                return Ok(());
            }
            scanned += 1;
            let plan = walk::plan(shared, item).await?;
            state.running.add(item, &plan);
            after = Some(item.blob_id);
        }
        if page.next.is_none() {
            state.done = Some(state.running);
            state.cursor = None;
            return Ok(());
        }
        after = page.next;
    }
}
