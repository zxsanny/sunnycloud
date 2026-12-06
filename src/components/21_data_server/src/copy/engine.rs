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

use std::path::Path;
use std::sync::Arc;

use contracts::{CopyStepSummary, DataServerRunError, Fault, StoredBlobs};
use sc_clock::{Clock, MonotonicInstant};
use sc_db::Db;
use tokio::sync::Mutex;
use uuid::Uuid;

use super::link::{CopyLink, LinkError, SpaceGauge};
use super::settings::CopySettings;
use super::staging::Staging;
use super::walk::Walk;
use crate::fault;
use crate::removal::owners::Owners;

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
    pub(super) fn from_link(error: LinkError, data_server_id: Uuid) -> Self {
        match error {
            LinkError::Unreachable => StepError::Halt(Halt::Unreachable),
            LinkError::Refused => StepError::Halt(Halt::Refused),
            other => StepError::Unexpected(fault::caused(
                "wanted list not read",
                Some(data_server_id),
                other,
            )),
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
}

pub(super) struct Shared {
    pub data_server_id: Uuid,
    pub ports: CopyPorts,
    pub settings: CopySettings,
    pub staging: Staging,
    /// The owners files the removals read (D23).
    pub owners: Owners,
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
                staging: Staging::new(staging_root, data_server_id),
                owners: Owners::new(book_root, data_server_id),
            }),
            state: Mutex::new(StepState::default()),
        }
    }

    pub fn data_server_id(&self) -> Uuid {
        self.shared.data_server_id
    }

    /// Pulls and verifies up to `limit` missing files. One step runs at a time.
    pub async fn copy_step(&self, limit: u32) -> Result<CopyStepSummary, DataServerRunError> {
        let mut state = self.state.lock().await;
        let now = self.shared.ports.clock.monotonic();
        if let Some(pause) = &state.pause
            && now < pause.until
        {
            return Err(pause.halt.error());
        }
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
            Err(StepError::Halt(halt)) => {
                let failures = state.pause.as_ref().map_or(1, |pause| pause.failures + 1);
                let pause = self.pause_after(failures);
                state.pause = Some(Pause {
                    halt,
                    failures,
                    until: now.checked_add(pause).unwrap_or(now),
                });
                Err(halt.error())
            }
            Err(StepError::Unexpected(fault)) => Err(DataServerRunError::Unexpected(fault)),
        }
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
