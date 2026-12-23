//! The Google Drive import (AZ-4723, contract `google_drive_import.md`): one run per person at a time, planned and
//! copied by a background job of 03 from Google's listing through the folder import's plan and write
//! ([`super::FolderImport`], AZ-4718). It runs with the browser closed and goes on after a server restart from its
//! last committed file. With "Keep in sync" on (AZ-4724) it then follows Drive's change list: new and changed
//! files are copied, moves and renames followed, deletions kept here. Nothing is ever written to Google Drive.
//! The person's pages follow a run live (AZ-4725): 03 announces its progress through [`DriveImportNotifier`] and 11
//! pushes it on the realtime channel to that person's sockets only.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;
use crate::identity::Principal;

/// What a run copies, and where to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveImportChoices {
    /// The Drive folders to copy, by Google's id; empty is the whole Drive ("My Drive").
    pub folders: Vec<String>,
    /// Also the files others shared with the person; they go under a folder "Shared with me".
    pub include_shared: bool,
    /// The folder below the person's root, `/`-separated; created when missing, never in a vault.
    pub target: String,
    /// After the copy, follow Drive's changes ([`DriveRunState::Syncing`]); the run's live setting.
    pub keep_in_sync: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveRunState {
    /// Waiting for the job to list the Drive and plan; nothing is copied yet.
    Planning,
    Running,
    Paused,
    /// Copied; following Drive's change list about once a minute ("Keep in sync").
    Syncing,
    Done,
    Cancelled,
    /// Stopped by [`DriveRun::failure`].
    Failed,
}

impl DriveRunState {
    /// The job still has work for a run in this state (a paused run waits for a resume); one per person.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Planning | Self::Running | Self::Paused | Self::Syncing
        )
    }
}

/// Why a run stopped before its end. The files copied before stay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriveRunFailure {
    /// The space check: the new bytes of the plan exceed the person's free space; nothing was copied.
    NoSpace {
        needed: u64,
        free: u64,
    },
    /// The person's space filled during the run.
    QuotaExceeded,
    StorageFull,
    /// Google refused the stored access: only a new connection helps.
    ReconnectNeeded,
    /// The person disconnected Google Drive.
    Disconnected,
    TargetInVault,
    TargetNotAFolder,
    /// The person moved or deleted a folder of the target during the run; a new run plans again.
    TreeChanged,
    AccountNotActive,
    /// Google refused to list the Drive, or answered in a shape the server does not read; a new run lists again.
    ListingRefused,
    /// The Drive (with the files shared with the person) has more items than one listing takes.
    DriveTooLarge,
}

/// A run as the person sees it. `bytes_total` and `files_total` are known once planned (the files to copy; for
/// Google Docs, Sheets, Slides and Drawings the size Google reports, the exported file may differ).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveRun {
    pub id: Uuid,
    pub state: DriveRunState,
    pub failure: Option<DriveRunFailure>,
    pub choices: DriveImportChoices,
    pub files_total: u64,
    pub bytes_total: u64,
    /// The person's free space when the run was planned.
    pub free_bytes: Option<u64>,
    pub files_done: u64,
    pub bytes_done: u64,
    /// Files with the same content already copied by an earlier run (or found in the target).
    pub already_there: u64,
    pub skipped: u64,
    /// The first skipped files in plan order, at most [`DRIVE_PROGRESS_SKIPPED_MAX`]; `skipped` counts them all.
    pub first_skipped: Vec<DriveSkippedFile>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveRunAction {
    Pause,
    Resume,
    Cancel,
    /// "Keep in sync" on: a done run follows Drive again from its kept change token.
    SyncOn,
    /// "Keep in sync" off: a syncing run is done; a planning, running or paused one ends done.
    SyncOff,
}

#[derive(Debug, Error)]
pub enum DriveImportError {
    /// No Google client is configured (the secret files `google_drive_client_id`, `google_drive_client_secret`).
    #[error("google drive import is off")]
    FeatureOff,
    #[error("google drive is not connected")]
    NotConnected,
    #[error("google drive needs a new connection")]
    ReconnectNeeded,
    #[error("google unavailable")]
    ProviderUnavailable,
    /// A start while a run is planning, running, paused or syncing, or an action the run's state does not allow.
    #[error("the import's state does not allow this")]
    StateConflict,
    #[error("no import run")]
    NoRun,
    #[error("the target `{0}` is not a valid path: {1}")]
    TargetInvalid(String, String),
    /// A folder id no Drive id can be (AZ-4731): refused before any call to Google.
    #[error("not a google drive folder id")]
    FolderInvalid,
    /// The person's Drive has no such folder, or it is in the trash.
    #[error("no such google drive folder")]
    FolderNotFound,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Start, steer and read the person's Drive import (a browser session).
#[async_trait]
pub trait DriveImportService: Send + Sync {
    /// Checks the connection and starts a run in [`DriveRunState::Planning`]; the job plans and copies.
    /// `FolderInvalid` when a chosen folder id is not one Drive could have made.
    async fn start(
        &self,
        principal: &Principal,
        choices: DriveImportChoices,
    ) -> Result<DriveRun, DriveImportError>;

    /// Pause (planning or running), resume (paused), cancel (planning, running, paused or syncing), or turn
    /// "Keep in sync" on or off, on the current run.
    async fn act(
        &self,
        principal: &Principal,
        action: DriveRunAction,
    ) -> Result<DriveRun, DriveImportError>;

    /// The active run, else the latest one; `None` before the first.
    async fn current(&self, principal: &Principal) -> Result<Option<DriveRun>, DriveImportError>;

    /// The folders directly inside `parent` (a Drive folder id; `None` is the top of "My Drive"), not in the
    /// trash, sorted by name, for the folder picker (AZ-4731): one read of Google per call with the person's own
    /// token, nothing kept. `FolderInvalid` for an id no Drive id can be, before any call to Google.
    async fn folders(
        &self,
        principal: &Principal,
        parent: Option<&str>,
    ) -> Result<Vec<DriveFolderEntry>, DriveImportError>;
}

/// One Drive folder in the folder picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveFolderEntry {
    pub id: String,
    pub name: String,
}

/// One skipped file of a run, as the person sees it: its path from the run's target and why it was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveSkippedFile {
    pub path: String,
    pub reason: String,
}

/// Where a run stands, as the person's pages show it live (AZ-4725). Each announcement is the whole picture, so one
/// that a socket misses is made good by the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveImportProgress {
    /// The person whose run it is: only their sockets are told.
    pub account: Uuid,
    pub run: Uuid,
    pub state: DriveRunState,
    pub failure: Option<DriveRunFailure>,
    pub files_total: u64,
    pub files_done: u64,
    pub bytes_total: u64,
    pub bytes_done: u64,
    /// The free space the plan was checked against; `None` until the run is planned.
    pub free_bytes: Option<u64>,
    /// While copying, the time the rest takes at the pace of the copy so far; `None` when there is no pace yet.
    pub time_left: Option<Duration>,
    /// Every skipped file of the run.
    pub skipped: u64,
    /// The first skipped files in plan order, at most [`DRIVE_PROGRESS_SKIPPED_MAX`].
    pub first_skipped: Vec<DriveSkippedFile>,
}

/// The most skipped files an announcement names.
pub const DRIVE_PROGRESS_SKIPPED_MAX: usize = 100;

/// The progress of the Drive imports, beside `ThumbNotifier` for previews: 03 announces a run's progress (about once
/// a second while it copies, and at once when its state changes), 11's sockets subscribe and keep their own
/// account's. `notify` never blocks; an announcement is lost only to a subscriber that falls behind.
pub trait DriveImportNotifier: Send + Sync {
    fn notify(&self, progress: DriveImportProgress);

    /// Sees every announcement made after this call returns.
    fn subscribe(&self) -> Box<dyn DriveImportSubscription>;
}

#[async_trait]
pub trait DriveImportSubscription: Send {
    /// The next announcement; one missed for falling behind is skipped, as the next one is the whole picture. Never
    /// completes once the notifier is gone.
    async fn next(&mut self) -> Arc<DriveImportProgress>;
}
