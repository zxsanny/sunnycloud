//! The data server role (ADR-019, AZ-4521): [`DataServerRole`] holds this data server's parts, implements
//! [`DataServerRun`] over them, and runs them in one loop ([`DataServerRole::run`]). [`enrol`] comes first, on every
//! start. 12 builds the parts from configuration and calls nothing else.

mod enrol;
mod ready;
mod run;

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    CheckInOutcome, CopyStatusItem, CopyStepSummary, DataServerRun, DataServerRunError, Janitor,
    KeyRefresh, MasterKeyring, RemovalStepSummary, RepairStepSummary, SelfCheckSummary,
    async_trait,
};
use sc_clock::Clock;
use tokio::sync::Mutex;
use uuid::Uuid;

pub use enrol::{EnrolError, enrol};
pub use ready::Missing;

use crate::copy::{CopyEngine, CopyTally, SpaceGauge};
use crate::dated::DatedCopyKeeper;
use crate::main_link::{MainLink, run_error};
use crate::receiver::KeyBundleReceiver;
use crate::removal::RemovalKeeper;
use crate::standby::{LagWatch, StandbyKeeper, StandbyPorts};
use crate::status::{CheckIn, CheckInMessage, StatusBook};
use crate::tunnel_client::ReplicationTunnelClient;

/// The loop's pace and step sizes; configuration.
#[derive(Debug, Clone, Copy)]
pub struct RoleSettings {
    /// One pass of the loop: standby, then (with the replica running) copy, removals, repair, self-check, the
    /// tally and dated copies, then the status report and the check-in. Well inside the 15 minutes of AC-1. The
    /// check-in goes once a pass, so D14's minute needs a tick of at most one minute (12 bounds the setting).
    pub tick: Duration,
    /// How often the sealed bundle is fetched again (D11); also at every start.
    pub key_refresh: Duration,
    /// Files one copy step and one repair step handle at most.
    pub step_files: u32,
    /// Copies one self-check step checks at most (its bytes are bounded by `CopySettings::check_budget`).
    pub check_files: u32,
    /// A main server clock further off than this is the `clock_skew` alarm (the removal keeper's `clock_limit`).
    pub clock_limit: Duration,
    /// Bytes the held copies may take (`CopySettings::space_limit`), for the status.
    pub space_limit: Option<u64>,
    /// The tunnel client's local port, which the standby connects to.
    pub tunnel_port: u16,
    /// How often the volume is swept of stale staging files (04's `orphan_sweep_interval`).
    pub stage_sweep: Duration,
}

/// What 12 builds for one enrolled data server.
pub struct RoleParts {
    pub id: Uuid,
    pub link: Arc<MainLink>,
    pub receiver: KeyBundleReceiver,
    /// The running keyring with its key folder: the ids it loaded go into a repeated confirmation.
    pub keyring: Arc<dyn MasterKeyring>,
    pub engine: CopyEngine,
    pub removal: RemovalKeeper,
    pub dated: DatedCopyKeeper,
    pub standby: StandbyKeeper,
    /// The standby's programs, stopped when the loop ends.
    pub postgres: Arc<dyn StandbyPorts>,
    pub lag: Arc<LagWatch>,
    pub tunnel: Arc<ReplicationTunnelClient>,
    pub space: Arc<dyn SpaceGauge>,
    /// 04's sweeper of the volume in its stages-only form: a copy cut off mid-write leaves a staging file (AZ-4564).
    pub stage_sweeper: Arc<dyn Janitor>,
    pub book: StatusBook,
    pub check_in: CheckIn,
    pub clock: Arc<dyn Clock>,
    pub release: String,
    pub settings: RoleSettings,
}

/// What the loop remembers between passes for the status.
#[derive(Debug, Default)]
struct Memory {
    tally: Option<CopyTally>,
    space_full: bool,
    dated_copy_failed: bool,
    key_bundle_rejected: bool,
    last_status: Option<CopyStatusItem>,
}

pub struct DataServerRole {
    parts: RoleParts,
    memory: Mutex<Memory>,
}

impl DataServerRole {
    pub fn new(parts: RoleParts) -> Self {
        DataServerRole {
            parts,
            memory: Mutex::new(Memory::default()),
        }
    }

    pub fn id(&self) -> Uuid {
        self.parts.id
    }

    /// Releases a mass-delete stop (operator command); `false` when none was in force.
    pub async fn release_freeze(&self) -> Result<bool, DataServerRunError> {
        self.parts.removal.release().await
    }

    /// Keeps every file a stop holds (operator command); how many were kept.
    pub async fn keep_files(&self) -> Result<u64, DataServerRunError> {
        self.parts.removal.keep_files().await
    }
}

#[async_trait]
impl DataServerRun for DataServerRole {
    /// The role is built for an enrolled data server; a join goes through [`enrol`] before it.
    async fn join(&self, join_code: &str) -> Result<Uuid, DataServerRunError> {
        self.parts.link.join(join_code).await
    }

    async fn refresh_keys(&self) -> Result<KeyRefresh, DataServerRunError> {
        let parts = &self.parts;
        if let Some(version) = parts.receiver.pending_version().await? {
            // D21: a password left pending by an earlier run is confirmed again with what the running ring loaded.
            if let Ok(ring) = parts.keyring.load_and_verify().await {
                let answer = parts
                    .link
                    .confirm(version, &ring.key_ids)
                    .await
                    .map_err(run_error)?;
                parts.receiver.confirmed(version, answer).await?;
            }
        }
        let bundle = parts.link.key_bundle().await.map_err(run_error)?;
        let received = match parts.receiver.receive(&bundle).await {
            Ok(received) => received,
            Err(error) => {
                if matches!(error, DataServerRunError::BundleRejected) {
                    self.memory.lock().await.key_bundle_rejected = true;
                }
                return Err(error);
            }
        };
        self.memory.lock().await.key_bundle_rejected = false;
        let answer = parts
            .link
            .confirm(received.version, &received.key_ids)
            .await
            .map_err(run_error)?;
        parts.receiver.confirmed(received.version, answer).await?;
        Ok(KeyRefresh {
            bundle_version: received.version,
            key_ids: received.key_ids,
            password_live: answer.password_live,
        })
    }

    async fn copy_step(&self, limit: u32) -> Result<CopyStepSummary, DataServerRunError> {
        let summary = self.parts.engine.copy_step(limit).await?;
        self.memory.lock().await.space_full = summary.stopped_full || summary.waiting_for_space > 0;
        Ok(summary)
    }

    async fn self_check_step(&self, limit: u32) -> Result<SelfCheckSummary, DataServerRunError> {
        self.parts.engine.self_check_step(limit).await
    }

    async fn repair_step(&self, limit: u32) -> Result<RepairStepSummary, DataServerRunError> {
        self.parts.engine.repair_step(limit).await
    }

    async fn removal_step(&self) -> Result<RemovalStepSummary, DataServerRunError> {
        self.parts.removal.removal_step().await
    }

    async fn check_in(&self) -> Result<CheckInOutcome, DataServerRunError> {
        let status = self.memory.lock().await.last_status.clone();
        let message = CheckInMessage::from_status(status.as_ref());
        Ok(self.parts.check_in.send(&message).await)
    }

    async fn status(&self) -> Result<Vec<CopyStatusItem>, DataServerRunError> {
        Ok(self
            .memory
            .lock()
            .await
            .last_status
            .clone()
            .into_iter()
            .collect())
    }
}
