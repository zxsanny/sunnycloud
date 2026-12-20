//! The Google Drive import job (AZ-4723): a janitor on 12's scheduler. A cycle claims the run whose turn it is
//! (`janitor_repo::claim_drive_run`), works on it in the run's account scope until its budget is spent, and hands
//! it back, so the people's runs take turns. A run in `planning` is listed, planned and checked for space, its
//! folders are created and its plan is stored; a run in `running` is copied file by file from its stored plan.
//! The person's pause or cancel is read between files. A run in `syncing` (AZ-4724) is claimed once its
//! `google_drive_sync_interval` has passed and reads Drive's change list (`super::syncing`). A claim lasts
//! `google_drive_import_lease` and is renewed while a file copies, so a restarted server (or a second one) takes the
//! run over only once the claim ran out.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    CycleStats, DriveAccess, DriveAccessToken, DriveConnectionError, DriveRunFailure,
    DriveRunState, ImportError, Janitor, JanitorError, async_trait,
};
use sc_clock::{Clock, MonotonicInstant, Timestamp};
use sc_db::{Db, DbError, DbTx, RunError, Scope};
use sc_observability::{log_error, log_warn};
use uuid::Uuid;

use super::google::{DriveSource, GoogleError};
use super::run_repo;
use crate::import::PgFolderImport;
use crate::janitor_repo;

/// Why a cycle stops working on a run before its budget is spent.
pub(super) enum Stop {
    /// The run ended, or is paused: nothing left to do now.
    Settled,
    /// Google or the person's uploads are busy, or the token could not be had: the next cycle tries again.
    Later,
    Failed(DriveRunFailure),
    Fault(Box<dyn std::error::Error + Send + Sync>),
}

impl From<DbError> for Stop {
    fn from(error: DbError) -> Self {
        Stop::Fault(Box::new(error))
    }
}

impl From<RunError<DbError>> for Stop {
    fn from(error: RunError<DbError>) -> Self {
        match error {
            RunError::Closure(error) | RunError::Db(error) => Stop::from(error),
        }
    }
}

pub struct DriveImportJob {
    pub(super) folders: Arc<PgFolderImport>,
    access: Arc<dyn DriveAccess>,
    pub(super) source: Arc<dyn DriveSource>,
    budget: Duration,
    pub(super) lease: Duration,
    pub(super) sync_interval: Duration,
}

impl DriveImportJob {
    pub fn new(
        folders: Arc<PgFolderImport>,
        access: Arc<dyn DriveAccess>,
        source: Arc<dyn DriveSource>,
        budget: Duration,
        lease: Duration,
        sync_interval: Duration,
    ) -> Self {
        DriveImportJob {
            folders,
            access,
            source,
            budget,
            lease,
            sync_interval,
        }
    }

    pub(super) fn db(&self) -> &Db {
        &self.folders.uploads.db
    }

    pub(super) fn clock(&self) -> &dyn Clock {
        self.folders.clock.as_ref()
    }

    pub(super) async fn in_account<T>(
        &self,
        account: Uuid,
        f: impl AsyncFnOnce(&mut DbTx) -> Result<T, DbError>,
    ) -> Result<T, Stop> {
        Ok(self.db().run(Scope::Account(account), f).await?)
    }

    pub(super) fn lease_end(&self) -> Timestamp {
        self.after_now(self.lease)
    }

    /// When a syncing run next reads the change list.
    pub(super) fn sync_due(&self) -> Timestamp {
        self.after_now(self.sync_interval)
    }

    fn after_now(&self, after: Duration) -> Timestamp {
        let now = self.clock().now_utc();
        let micros = i64::try_from(after.as_micros()).unwrap_or(i64::MAX);
        Timestamp::from_unix_micros(now.as_unix_micros().saturating_add(micros))
    }

    /// One run until `deadline`: what it settled to, and the files it handled.
    async fn work(&self, run: Uuid, account: Uuid, deadline: MonotonicInstant) -> (Stop, u64) {
        let row = match self
            .in_account(account, async |tx| run_repo::by_id(tx, run, false).await)
            .await
        {
            Ok(Some(row)) => row,
            Ok(None) => return (Stop::Settled, 0),
            Err(stop) => return (stop, 0),
        };
        match row.state {
            DriveRunState::Planning => (self.plan(&row).await, 0),
            DriveRunState::Running => self.copy(&row, deadline).await,
            DriveRunState::Syncing => (self.sync(&row).await, 0),
            _ => (Stop::Settled, 0),
        }
    }

    async fn token(&self, account: Uuid) -> Result<DriveAccessToken, Stop> {
        self.access
            .access_token(account)
            .await
            .map_err(|error| match error {
                DriveConnectionError::ReconnectNeeded => {
                    Stop::Failed(DriveRunFailure::ReconnectNeeded)
                }
                DriveConnectionError::NotConnected | DriveConnectionError::FeatureOff => {
                    Stop::Failed(DriveRunFailure::Disconnected)
                }
                DriveConnectionError::ProviderUnavailable => Stop::Later,
                other => Stop::Fault(Box::new(other)),
            })
    }

    /// A Google call with a fresh token once when Google refuses the one held.
    pub(super) async fn with_token<T, F, Fut>(
        &self,
        account: Uuid,
        token: &mut Option<DriveAccessToken>,
        call: F,
    ) -> Result<Result<T, GoogleError>, Stop>
    where
        F: Fn(DriveAccessToken) -> Fut,
        Fut: Future<Output = (DriveAccessToken, Result<T, GoogleError>)>,
    {
        for attempt in 0..2 {
            let held = match token.take() {
                Some(held) => held,
                None => self.token(account).await?,
            };
            let (held, result) = call(held).await;
            match result {
                Err(GoogleError::Unauthorized) if attempt == 0 => continue,
                other => {
                    *token = Some(held);
                    return Ok(other);
                }
            }
        }
        Err(Stop::Failed(DriveRunFailure::ReconnectNeeded))
    }

    /// Records how the cycle left the run, and hands the run to the next cycle.
    async fn settle(&self, run: Uuid, account: Uuid, stop: Stop) -> Result<(), JanitorError> {
        let now = self.clock().now_utc();
        let result = match &stop {
            Stop::Failed(failure) => {
                self.in_account(account, async |tx| {
                    run_repo::fail(tx, run, failure, now).await?;
                    run_repo::renew(tx, run, now).await
                })
                .await
            }
            _ => {
                self.in_account(account, async |tx| run_repo::renew(tx, run, now).await)
                    .await
            }
        };
        if let Stop::Fault(error) = stop {
            log_error!(
                "google drive import: a run failed this cycle",
                account_id = account,
                err = &*error
            );
            return Err(JanitorError::Unexpected(error));
        }
        result.map_err(|stop| match stop {
            Stop::Fault(error) => JanitorError::Unexpected(error),
            _ => JanitorError::Unexpected(
                "google drive import: the run could not be handed back".into(),
            ),
        })
    }
}

#[async_trait]
impl Janitor for DriveImportJob {
    fn name(&self) -> &'static str {
        "google_drive_import"
    }

    async fn run_cycle(&self, _now: Timestamp) -> Result<CycleStats, JanitorError> {
        let clock = self.clock();
        let deadline = clock
            .monotonic()
            .checked_add(self.budget)
            .unwrap_or_else(|| clock.monotonic());
        let mut processed = 0;
        while clock.monotonic() < deadline {
            let claimed =
                janitor_repo::claim_drive_run(self.db(), clock.now_utc(), self.lease_end())
                    .await
                    .map_err(|error| JanitorError::Unexpected(Box::new(error)))?;
            let Some((run, account)) = claimed else {
                break;
            };
            let (stop, handled) = self.work(run, account, deadline).await;
            processed += handled;
            let later = matches!(stop, Stop::Later);
            self.settle(run, account, stop).await?;
            // Google or the uploads are busy: the next cycle tries again rather than this one spinning.
            if later {
                if clock.monotonic() < deadline {
                    log_warn!(
                        "google drive import: a run waits for the next cycle",
                        account_id = account
                    );
                }
                break;
            }
        }
        Ok(CycleStats { processed })
    }
}

/// What the person sees of an import refusal, or why the cycle stops.
pub(super) fn import_stop(error: ImportError) -> Stop {
    match error {
        ImportError::NoSpace { needed, free } => {
            Stop::Failed(DriveRunFailure::NoSpace { needed, free })
        }
        ImportError::QuotaExceeded => Stop::Failed(DriveRunFailure::QuotaExceeded),
        ImportError::StorageFull => Stop::Failed(DriveRunFailure::StorageFull),
        ImportError::AccountNotActive | ImportError::AccountNotFound => {
            Stop::Failed(DriveRunFailure::AccountNotActive)
        }
        ImportError::TargetInVault(_) => Stop::Failed(DriveRunFailure::TargetInVault),
        ImportError::TargetNotAFolder(_) => Stop::Failed(DriveRunFailure::TargetNotAFolder),
        ImportError::TreeChanged(_) | ImportError::TargetInvalid(..) => {
            Stop::Failed(DriveRunFailure::TreeChanged)
        }
        ImportError::Busy => Stop::Later,
        ImportError::Unexpected(error) => Stop::Fault(error),
    }
}

pub(super) fn google_stop(error: GoogleError) -> Stop {
    match error {
        GoogleError::Unavailable(_) => Stop::Later,
        GoogleError::Unauthorized => Stop::Failed(DriveRunFailure::ReconnectNeeded),
        other => Stop::Fault(Box::new(other)),
    }
}
