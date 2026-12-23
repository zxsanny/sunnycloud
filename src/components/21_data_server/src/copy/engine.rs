//! `CopyEngine`: the data server's copy step (D22). Each step pages the main server's wanted list from where the last
//! step stopped (in memory; a restart starts at the beginning), at most `scan_budget` listed files per step, skips
//! files the volume holds (04's `stored_len`), counts files whose master key the ring lacks as waiting for key
//! without fetching them, and pulls the missing ones by id in byte ranges from the holders the list names, at most
//! `lanes` at a time. A file counts once 04's `offer` installs it or keeps a passing held copy. The volume is the
//! only record of what is held; nothing is written to the replica database and nothing held is ever removed here.
//! Before a candidate is offered, its account and kind are appended to the owners files the removals read (D23).
//!
//! When the main server is unreachable or refuses the credential the step fails with `MainUnreachable` or `Revoked`
//! and the next steps fail the same way without a call until a pause has passed; the pause doubles from
//! `backoff_base` up to `backoff_max` and ends with the first step that reaches the main server.
//!
//! The same engine runs the repair step (`repair.rs`: this server's verified copies offered for the files the main
//! server needs repaired) and the self-check (`self_check.rs`: held copies checked against their records at a paced
//! rate, a damaged one fetched again through the same transfers) (AZ-4515). The three steps share the pause and run
//! one at a time; each keeps its own position in memory.

use std::path::Path;
use std::sync::Arc;

use contracts::{
    CopyStepSummary, DataServerRunError, Fault, RepairStepSummary, SelfCheckSummary, StoredBlobs,
};
use sc_clock::{Clock, MonotonicInstant};
use sc_db::Db;
use tokio::sync::Mutex;
use uuid::Uuid;

use super::link::{CopyLink, LinkError, SpaceGauge};
use super::record_repo;
use super::settings::CopySettings;
use super::staging::Staging;
use super::tally::{self, CopyTally, TallyState};
use super::walk::Walk;
use super::{repair, self_check};
use crate::fault;
use crate::removal::owners::Owners;
use sc_observability::log_warn;

/// What the run loop wires in (AZ-4521).
pub struct CopyPorts {
    pub link: Arc<dyn CopyLink>,
    /// This data server's volume (04's `FileStoredBlobs` without unavailable marks).
    pub stored: Arc<dyn StoredBlobs>,
    /// The read-only replica of the main database: the records copies are checked against.
    pub replica: Db,
    pub space: Arc<dyn SpaceGauge>,
    pub clock: Arc<dyn Clock>,
}

/// Why the main server stopped a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Halt {
    Unreachable,
    Refused,
}

impl Halt {
    fn error(self) -> DataServerRunError {
        match self {
            Halt::Unreachable => DataServerRunError::MainUnreachable,
            Halt::Refused => DataServerRunError::Revoked,
        }
    }
}

pub(super) enum StepError {
    Halt(Halt),
    Unexpected(Fault),
}

impl StepError {
    /// A failure of the link that ends the step: unreachable and refused pause it, anything else is unexpected.
    pub(super) fn from_link(what: &'static str, error: LinkError, data_server_id: Uuid) -> Self {
        match error {
            LinkError::Unreachable => StepError::Halt(Halt::Unreachable),
            LinkError::Refused => StepError::Halt(Halt::Refused),
            other => StepError::Unexpected(fault::caused(what, Some(data_server_id), other)),
        }
    }
}

struct Pause {
    halt: Halt,
    failures: u32,
    until: MonotonicInstant,
}

#[derive(Default)]
struct StepState {
    /// The step continues after this blob id; `None` starts at the beginning of the list.
    cursor: Option<Uuid>,
    /// The file the cursor was held before because it was not fetched; tried once more first.
    held_back: Option<Uuid>,
    pause: Option<Pause>,
    /// The repair step continues after this id of the main server's repair needs.
    repair_cursor: Option<Uuid>,
    /// The self-check continues after this held id.
    check_cursor: Option<Uuid>,
    /// Damaged copies not repaired in the self-check pass in progress, and in the last finished one.
    unrepaired_running: u64,
    unrepaired_done: Option<u64>,
    tally: TallyState,
}

impl StepState {
    /// The error of a pause still in force at `now`.
    fn paused(&self, now: MonotonicInstant) -> Result<(), DataServerRunError> {
        match &self.pause {
            Some(pause) if now < pause.until => Err(pause.halt.error()),
            _ => Ok(()),
        }
    }
}

pub(super) struct Shared {
    pub data_server_id: Uuid,
    pub ports: CopyPorts,
    pub settings: CopySettings,
    /// The limit set on the main server, as last read from the replica.
    pub set_limit: std::sync::Mutex<Option<u64>>,
    pub staging: Staging,
    /// The owners files the removals read (D23).
    pub owners: Owners,
}

impl Shared {
    /// The smaller of this machine's own limit and the one set on the main server.
    pub fn space_limit(&self) -> Option<u64> {
        let set = *self
            .set_limit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        [self.settings.space_limit, set].into_iter().flatten().min()
    }

    /// Reads the limit set on the main server. When it cannot be read (a main server of an older release has no such
    /// table) the last one stays, and copying goes on.
    pub async fn read_set_limit(&self) {
        match record_repo::space_limit(&self.ports.replica, self.data_server_id).await {
            Ok(limit) => {
                *self
                    .set_limit
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    limit.map(|bytes| u64::try_from(bytes).unwrap_or(0));
            }
            Err(error) => log_warn!(
                "space limit not read",
                err_code = "space_limit_not_read",
                err = &error
            ),
        }
    }

    /// Makes the owner-only staging folder the transfers write to.
    pub async fn create_staging(&self) -> Result<(), Fault> {
        let (staging, id) = (self.staging.clone(), self.data_server_id);
        tokio::task::spawn_blocking(move || staging.create())
            .await
            .map_err(|error| fault::caused("staging task failed", Some(id), error))?
            .map_err(|error| fault::caused("staging folder not made", Some(id), error))
    }
}

/// The copy engine of one data server. Everything it keeps (the staging folder, the position in the list, the
/// pause) is its own, under its own data server id, so several data servers never share state (AC-8).
pub struct CopyEngine {
    shared: Arc<Shared>,
    state: Mutex<StepState>,
}

impl CopyEngine {
    /// `staging_root` holds the staging folder `<staging_root>/<data_server_id>`, and `book_root` the owners folder
    /// `<book_root>/<data_server_id>/owners` the removal keeper reads; both belong on the data server's volume,
    /// outside 04's blob root.
    pub fn new(
        data_server_id: Uuid,
        staging_root: &Path,
        book_root: &Path,
        ports: CopyPorts,
        settings: CopySettings,
    ) -> Self {
        CopyEngine {
            shared: Arc::new(Shared {
                data_server_id,
                ports,
                settings: settings.bounded(),
                set_limit: std::sync::Mutex::default(),
                staging: Staging::new(staging_root, data_server_id),
                owners: Owners::new(book_root, data_server_id),
            }),
            state: Mutex::new(StepState::default()),
        }
    }

    /// Bytes the held copies may take; `None` is no limit.
    pub fn space_limit(&self) -> Option<u64> {
        self.shared.space_limit()
    }

    pub fn data_server_id(&self) -> Uuid {
        self.shared.data_server_id
    }

    /// Pulls and verifies up to `limit` missing files. One step runs at a time.
    pub async fn copy_step(&self, limit: u32) -> Result<CopyStepSummary, DataServerRunError> {
        let mut state = self.state.lock().await;
        let now = self.shared.ports.clock.monotonic();
        state.paused(now)?;
        let walk = Walk::new(
            Arc::clone(&self.shared),
            limit,
            state.cursor,
            state.held_back,
        );
        match walk.run().await {
            Ok(reached) => {
                state.cursor = reached.cursor;
                state.held_back = reached.held_back;
                state.pause = None;
                Ok(reached.summary)
            }
            Err(error) => Err(self.failed(&mut state, now, error)),
        }
    }

    /// Offers this server's verified copies of up to `limit` files the main server needs repaired (AZ-4515). The
    /// needs are paged from where the last step stopped (in memory; the end of the list starts the next step at the
    /// beginning). A file this server does not hold, whose record the replica lacks or names a key it does not hold
    /// (AC-7), or whose copy fails its own check is not offered.
    pub async fn repair_step(&self, limit: u32) -> Result<RepairStepSummary, DataServerRunError> {
        let mut state = self.state.lock().await;
        let now = self.shared.ports.clock.monotonic();
        state.paused(now)?;
        match repair::run(&self.shared, limit, state.repair_cursor).await {
            Ok(reached) => {
                state.repair_cursor = reached.cursor;
                state.pause = None;
                Ok(reached.summary)
            }
            Err(error) => Err(self.failed(&mut state, now, error)),
        }
    }

    /// Checks up to `limit` held copies, and at most `check_budget` stored bytes, against their records from where
    /// the last step stopped (AZ-4515). A damaged copy is fetched again from a listed holder; while the main server is
    /// paused, or once it stops answering in this step, the copies are still checked and the damaged ones wait.
    pub async fn self_check_step(
        &self,
        limit: u32,
    ) -> Result<SelfCheckSummary, DataServerRunError> {
        let mut state = self.state.lock().await;
        let now = self.shared.ports.clock.monotonic();
        let may_fetch = state.paused(now).is_ok();
        let checked = self_check::run(&self.shared, limit, state.check_cursor, may_fetch)
            .await
            .map_err(DataServerRunError::Unexpected)?;
        let summary = checked.summary;
        state.unrepaired_running += summary.damaged.saturating_sub(summary.refetched);
        if checked.cursor.is_none() {
            state.unrepaired_done = Some(std::mem::take(&mut state.unrepaired_running));
        }
        state.check_cursor = checked.cursor;
        if let Some(halt) = checked.halt {
            self.pause(&mut state, now, halt);
        } else if checked.reached_main {
            state.pause = None;
        }
        Ok(checked.summary)
    }

    /// Counts up to `scan_budget` more listed files of the tally's pass (AZ-4520), and returns the latest finished
    /// pass. While the main server is paused the pass waits and the last finished one is returned.
    pub async fn tally_step(&self) -> Result<Option<CopyTally>, DataServerRunError> {
        let mut state = self.state.lock().await;
        let ports = &self.shared.ports;
        let now = ports.clock.monotonic();
        if state.paused(now).is_err() {
            return Ok(state.tally.done);
        }
        let started = ports.clock.now_utc();
        let mut tally = std::mem::take(&mut state.tally);
        let ran = tally::run(&self.shared, &mut tally, started).await;
        state.tally = tally;
        match ran {
            Ok(()) => Ok(state.tally.done),
            Err(error) => Err(self.failed(&mut state, now, error)),
        }
    }

    /// Damaged copies the last finished self-check pass could not repair (the `DamagedCopy` alarm); `None` before
    /// the first pass ends.
    pub async fn unrepaired(&self) -> Option<u64> {
        self.state.lock().await.unrepaired_done
    }

    /// The step's error; a halt starts or lengthens the pause.
    fn failed(
        &self,
        state: &mut StepState,
        now: MonotonicInstant,
        error: StepError,
    ) -> DataServerRunError {
        match error {
            StepError::Halt(halt) => {
                self.pause(state, now, halt);
                halt.error()
            }
            StepError::Unexpected(fault) => DataServerRunError::Unexpected(fault),
        }
    }

    fn pause(&self, state: &mut StepState, now: MonotonicInstant, halt: Halt) {
        let failures = state.pause.as_ref().map_or(1, |pause| pause.failures + 1);
        let pause = self.pause_after(failures);
        state.pause = Some(Pause {
            halt,
            failures,
            until: now.checked_add(pause).unwrap_or(now),
        });
    }

    /// `backoff_base` doubled for each failure after the first, at most `backoff_max`.
    fn pause_after(&self, failures: u32) -> std::time::Duration {
        let settings = &self.shared.settings;
        let doublings = failures.saturating_sub(1).min(31);
        settings
            .backoff_base
            .checked_mul(1_u32 << doublings)
            .unwrap_or(settings.backoff_max)
            .min(settings.backoff_max)
    }
}
