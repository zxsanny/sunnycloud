//! `DataServerRun`: the steps the run loop of 12 calls on a data server, and the status 07 and 11 show.

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// What needs attention. "Waiting for key" is a status count, never an alarm and never damage (AC-80).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlarmCode {
    CopyBehind,
    DatabaseBehind,
    MassDeleteFreeze,
    SpaceFull,
    DamagedCopy,
    ClockSkew,
    DatedCopyFailed,
    /// The last sealed key bundle was rejected (it did not open, was older than the one held, or its ring did not
    /// match this server's key check file); the keys held before stay in use.
    KeyBundleRejected,
    /// The status could not be evaluated; never reported as "all well".
    StatusUnknown,
}

/// One data server's copy status. `None` for a value that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyStatusItem {
    pub data_server_id: Uuid,
    pub files_missing: Option<u64>,
    pub bytes_missing: Option<u64>,
    pub waiting_for_key: Option<u64>,
    pub database_lag_seconds: Option<u64>,
    pub last_contact_at: Option<Timestamp>,
    pub alarms: Vec<AlarmCode>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CopyStepSummary {
    pub verified: u64,
    pub rejected: u64,
    pub waiting_for_key: u64,
    /// The space limit stopped the step.
    pub stopped_full: bool,
    /// Missing files the step reached but did not fetch because the next one would cross the space limit or the
    /// free-space floor, or that 04 refused for space.
    pub waiting_for_space: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemovalStepSummary {
    pub removed: u64,
    pub accounts_erased: u64,
    /// Removals are frozen by a mass deletion or held by the clock or lag rule.
    pub held: bool,
}

/// The keys this data server holds after opening its latest sealed bundle: the ids its running keyring has loaded
/// (D20). `password_live`: the main server answered that the bundle's replication password is live, and this server
/// now uses it; otherwise it keeps the password it had (D21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRefresh {
    pub bundle_version: i64,
    pub key_ids: Vec<i16>,
    pub password_live: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SelfCheckSummary {
    /// Copies checked against their records (passed or failed).
    pub checked: u64,
    /// Copies that failed their check. Each is fetched again from a listed holder and counts again only once 04
    /// installed a passing copy; one never offered as a repair.
    pub damaged: u64,
    /// Damaged copies replaced in this step by a verified copy; `damaged - refetched` could not be repaired now
    /// (no listed holder, or every holder failed) and stay as they are.
    pub refetched: u64,
    /// Copies whose record names a key this server does not hold yet: not checked, never damage (AC-80).
    pub waiting_for_key: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RepairStepSummary {
    /// Verified copies offered to the main server for files it lacks or found damaged.
    pub offered: u64,
    pub repaired: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckInOutcome {
    /// No check-in address is set: nothing was sent.
    NotConfigured,
    Sent,
    /// The call failed; the status keeps the last successful check-in.
    Failed,
}

#[derive(Debug, Error)]
pub enum DataServerRunError {
    /// The main server cannot be reached; nothing was decided from it.
    #[error("main server unreachable")]
    MainUnreachable,
    /// This server's token was revoked; it stops copying.
    #[error("revoked")]
    Revoked,
    /// The join code was unknown, expired or used.
    #[error("join refused")]
    JoinRefused,
    /// The sealed bundle did not open with this server's private key, or named a known key id with other key
    /// material than this server's key check file holds; nothing was replaced.
    #[error("key bundle rejected")]
    BundleRejected,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Data server role. Every step is short and holds no transaction across a transfer.
#[async_trait]
pub trait DataServerRun: Send + Sync {
    /// Setup: makes this server's key pair, exchanges the join code for its token and keeps both readable by its
    /// own account only. Returns its data server id.
    async fn join(&self, join_code: &str) -> Result<Uuid, DataServerRunError>;

    /// Fetches the sealed bundle, checks it against this server's key check file, installs and loads new keys
    /// (D20) and confirms the version and the loaded key ids to the main server; switches to the bundle's replication
    /// password only when the main server answers it is live (D21). Run at start, before keys are needed, and on
    /// every connect; a password still pending from an earlier run is confirmed again first.
    async fn refresh_keys(&self) -> Result<KeyRefresh, DataServerRunError>;

    /// Pulls and verifies up to `limit` missing files.
    async fn copy_step(&self, limit: u32) -> Result<CopyStepSummary, DataServerRunError>;

    /// Checks up to `limit` held copies against their records.
    async fn self_check_step(&self, limit: u32) -> Result<SelfCheckSummary, DataServerRunError>;

    /// Offers verified copies of files the main server lacks or found damaged.
    async fn repair_step(&self, limit: u32) -> Result<RepairStepSummary, DataServerRunError>;

    /// Applies removals whose delay passed, unless frozen or held; erases deleted accounts at once.
    async fn removal_step(&self) -> Result<RemovalStepSummary, DataServerRunError>;

    /// Calls this machine's check-in address with "all well" or the alarm codes and counts.
    async fn check_in(&self) -> Result<CheckInOutcome, DataServerRunError>;

    /// Zero or more items, one per data server this machine knows about.
    async fn status(&self) -> Result<Vec<CopyStatusItem>, DataServerRunError>;
}
