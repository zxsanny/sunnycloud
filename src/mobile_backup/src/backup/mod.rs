//! The backup loop (17 §5): one run per `Backup`, new assets from the change token and the visible-id diff stored
//! as rows, hashes saved ahead of the uploads, uploads through `sync-core` with stable keys. A kill at any point
//! leaves a checkpoint the next run continues from; nothing is ever marked `uploaded` before its acknowledgement.

mod discovery;
mod folder;
mod pipeline;
mod reinstall;
mod sink;
mod verdict;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use sc_clock::{Clock, SystemClock};
use sync_core::{BatchSink, SyncError};
use tracing::warn;
use uuid::Uuid;

use crate::api::BackupApi;
use crate::checkpoint::{
    ACCESS_LEVEL_KEY, AssetStore, CheckpointDb, DbError, SqliteCheckpointStore,
};
use crate::config::AndroidConfig;
use crate::outcome::{BackupOutcome, PauseReason, RunContext, RunError, SkipReason, Trigger};
use crate::source::{AccessLevel, AssetSource};
use pipeline::Run;
use verdict::Halt;

/// How often an asset that ended `failed` is tried again, each time the app is opened, until it changes (D43).
const RETRIES_OF_A_FAILED_ASSET: u32 = 3;

pub struct Backup {
    api: Arc<dyn BackupApi>,
    assets: Arc<AssetStore>,
    store: Arc<SqliteCheckpointStore>,
    config: AndroidConfig,
    device_id: Uuid,
    device_label: String,
    running: AtomicBool,
    cancel: AtomicBool,
    /// The run stopped at the account's own quota, not at the free space of the server, which is the same pause.
    account_full: AtomicBool,
}

/// Holds the run flag of one `Backup` and releases it when the run ends, however it ends.
struct RunGuard<'a>(&'a AtomicBool);

impl<'a> RunGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Option<Self> {
        let taken = flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire);
        taken.is_ok().then(|| Self(flag))
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Backup {
    /// The checkpoint database opens on the first run, not here. `device_id` is the account's id of this device, the
    /// same in every process of the app: it is the first input of every `client_key`. Keep one `Backup` per
    /// process: the run flag is its own, and a second one over the same database would not exclude the first.
    pub fn new(
        api: Arc<dyn BackupApi>,
        db: Arc<CheckpointDb>,
        config: AndroidConfig,
        device_id: Uuid,
        device_label: String,
    ) -> Self {
        Self {
            api,
            assets: Arc::new(AssetStore::new(Arc::clone(&db))),
            store: Arc::new(SqliteCheckpointStore::new(db)),
            config,
            device_id,
            device_label,
            running: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            account_full: AtomicBool::new(false),
        }
    }

    /// Ends the run in progress `Partial`: its next check stops, and the sync client ends the operations in flight
    /// with `Cancelled`. That client stays cancelled for good, so later runs need a new `Backup` over a new client.
    /// Without a run in progress this does nothing.
    pub fn cancel(&self) {
        if self.running.load(Ordering::Acquire) {
            self.cancel.store(true, Ordering::Release);
            self.api.cancel();
        }
    }

    /// Runs the backup unless another run of this `Backup` is in progress, then answers `Skipped(AlreadyRunning)`
    /// without any call to the sync API. Pauses and the errors of single assets are settled inside
    /// (`backup_core.md` § Wire errors); the `Err` cases are the ones the host must see, `Sync(Unauthorized)` being
    /// `TokenRejected`.
    pub async fn run_backup(
        &self,
        ctx: RunContext,
        source: Arc<dyn AssetSource>,
    ) -> Result<BackupOutcome, RunError> {
        let Some(_guard) = RunGuard::acquire(&self.running) else {
            return Ok(BackupOutcome::Skipped(SkipReason::AlreadyRunning));
        };
        self.cancel.store(false, Ordering::Release);
        self.account_full.store(false, Ordering::Release);
        self.assets.begin_run()?;
        let outcome = match self.run(&ctx, &source).await {
            Ok(outcome) => outcome,
            Err(Halt::Pause(reason)) => BackupOutcome::Paused(reason),
            Err(Halt::Error(RunError::Sync(SyncError::Cancelled))) => self.partial()?,
            Err(Halt::Error(error)) => return Err(error),
        };
        match outcome {
            BackupOutcome::Paused(reason) => {
                self.assets.set_paused(reason.as_text())?;
                if self.account_full.load(Ordering::Acquire) {
                    self.read_storage().await?;
                }
            }
            BackupOutcome::Completed => {
                let now_ms = SystemClock::new().now_utc().as_unix_micros() / 1000;
                self.assets.set_last_backup(now_ms)?;
            }
            BackupOutcome::Partial { .. } | BackupOutcome::Skipped(_) => {}
        }
        Ok(outcome)
    }

    /// The numbers beside "storage full". The pause is true without them, so a failed request only leaves them out.
    async fn read_storage(&self) -> Result<(), DbError> {
        match self.api.account().await {
            Ok(account) => self
                .assets
                .set_storage(account.quota.used, account.quota.effective_limit),
            Err(error) => {
                warn!(%error, "the storage of the account could not be read");
                Ok(())
            }
        }
    }

    async fn run(
        &self,
        ctx: &RunContext,
        source: &Arc<dyn AssetSource>,
    ) -> Result<BackupOutcome, Halt> {
        if let Some(reason) = ctx.network_policy.pause() {
            return Ok(BackupOutcome::Paused(reason));
        }
        let level = source.access_level()?;
        if level == AccessLevel::Denied {
            self.assets
                .set_cursor_text(ACCESS_LEVEL_KEY, level.as_text())?;
            return Ok(BackupOutcome::Paused(PauseReason::PermissionDenied));
        }
        self.resume_batches().await?;
        let listed_now = self
            .list_server_files()
            .await
            .map_err(|error| self.halt_run(error))?;
        self.discover(ctx, source.as_ref(), level)?;
        if ctx.trigger == Trigger::AppOpen {
            self.assets.retry_failed(RETRIES_OF_A_FAILED_ASSET)?;
        }
        Run::new(self, *ctx, Arc::clone(source), listed_now)
            .work()
            .await
    }

    fn partial(&self) -> Result<BackupOutcome, RunError> {
        Ok(BackupOutcome::Partial {
            remaining: self.assets.pending_count()?,
        })
    }

    /// Finishes the batches an earlier run did not store the results of. An asset whose bytes the server does not
    /// have stays pending, and this run uploads it.
    async fn resume_batches(&self) -> Result<(), Halt> {
        let sink = Arc::clone(&self.assets) as Arc<dyn BatchSink>;
        self.api
            .resume_batches(self.store.clone(), sink)
            .await
            .map_err(|error| self.halted(error))
    }
}
