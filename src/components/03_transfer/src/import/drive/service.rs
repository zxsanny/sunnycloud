//! `DriveImportService` (AZ-4723): start, pause, resume and cancel a person's Google Drive run, turn its "Keep in
//! sync" on and off (AZ-4724), and read it. The job (`super::job`) does the work; these calls only write the run's
//! row, and announce the run's new state to the person's pages after the commit (AZ-4725).

use std::sync::Arc;

use contracts::{
    DriveAccess, DriveAccessToken, DriveConnectionError, DriveFolderEntry, DriveImportChoices,
    DriveImportError, DriveImportNotifier, DriveImportService, DriveRun, DriveRunAction,
    DriveRunState, ImportError, Principal, async_trait,
};
use sc_clock::Clock;
use sc_db::{Db, DbError, RunError, Scope};
use sc_ids::new_id;

use super::folders::{is_drive_id, subfolders};
use super::google::{DriveSource, GoogleError};
use super::plan::after_action;
use super::progress;
use super::run_repo::{self, ONE_ACTIVE};
use crate::import::target_levels;

pub struct PgDriveImport {
    db: Db,
    access: Arc<dyn DriveAccess>,
    clock: Arc<dyn Clock>,
    progress: Arc<dyn DriveImportNotifier>,
    /// Google, for the folder picker's reads (AZ-4731); the copies are the job's.
    source: Arc<dyn DriveSource>,
}

impl PgDriveImport {
    pub fn new(
        db: Db,
        access: Arc<dyn DriveAccess>,
        clock: Arc<dyn Clock>,
        progress: Arc<dyn DriveImportNotifier>,
        source: Arc<dyn DriveSource>,
    ) -> Self {
        PgDriveImport {
            db,
            access,
            clock,
            progress,
            source,
        }
    }

    /// A fresh access token, or why the person cannot have one.
    async fn token(&self, account: uuid::Uuid) -> Result<DriveAccessToken, DriveImportError> {
        self.access
            .access_token(account)
            .await
            .map_err(|error| match error {
                DriveConnectionError::FeatureOff => DriveImportError::FeatureOff,
                DriveConnectionError::NotConnected => DriveImportError::NotConnected,
                DriveConnectionError::ReconnectNeeded => DriveImportError::ReconnectNeeded,
                DriveConnectionError::ProviderUnavailable => DriveImportError::ProviderUnavailable,
                other => DriveImportError::Unexpected(Box::new(other)),
            })
    }

    async fn announce(&self, account: uuid::Uuid, run: &DriveRun) {
        let notifier = self.progress.as_ref();
        progress::announce(&self.db, notifier, account, run.id, None, None).await;
    }
}

/// The outcome of a person's action on the current run.
enum Acted {
    Done(Box<DriveRun>),
    NoRun,
    NotNow,
}

#[async_trait]
impl DriveImportService for PgDriveImport {
    async fn start(
        &self,
        principal: &Principal,
        choices: DriveImportChoices,
    ) -> Result<DriveRun, DriveImportError> {
        let account = principal.account_id;
        target_levels(&choices.target).map_err(|error| match error {
            ImportError::TargetInvalid(target, why) => DriveImportError::TargetInvalid(target, why),
            other => DriveImportError::Unexpected(Box::new(other)),
        })?;
        // A chosen id is later written into a Google query and, when missing, into a folder name: refuse junk here.
        if !choices.folders.iter().all(|id| is_drive_id(id)) {
            return Err(DriveImportError::FolderInvalid);
        }
        // The connection is checked before a run exists: a token is had now, or the person is told why not.
        self.token(account).await?;
        let id = new_id(self.clock.as_ref());
        let started_at = self.clock.now_utc();
        let inserted = self
            .db
            .run(Scope::Account(account), async |tx| {
                run_repo::insert_run(tx, id, account, &choices, started_at).await?;
                run_repo::by_id(tx, id, false).await
            })
            .await;
        match inserted {
            Ok(Some(row)) => {
                // A run that was just inserted has skipped nothing yet.
                let run = row.view(Vec::new());
                self.announce(account, &run).await;
                Ok(run)
            }
            Ok(None) => Err(DriveImportError::Unexpected(
                "the new google drive run was not found".into(),
            )),
            Err(RunError::Closure(DbError::UniqueViolation { constraint }))
                if constraint.as_deref() == Some(ONE_ACTIVE) =>
            {
                Err(DriveImportError::StateConflict)
            }
            Err(error) => Err(unexpected(error)),
        }
    }

    async fn act(
        &self,
        principal: &Principal,
        action: DriveRunAction,
    ) -> Result<DriveRun, DriveImportError> {
        let account = principal.account_id;
        let now = self.clock.now_utc();
        let acted = self
            .db
            .run(Scope::Account(account), async |tx| {
                let Some(row) = run_repo::current(tx, account, true).await? else {
                    return Ok(Acted::NoRun);
                };
                let can_sync = row.change_token.is_some();
                let Ok(after) = after_action(row.state, row.planned, can_sync, action) else {
                    return Ok(Acted::NotNow);
                };
                if after.state == DriveRunState::Syncing && row.state != DriveRunState::Syncing {
                    run_repo::to_syncing(tx, row.id, now).await?;
                } else if after.state != row.state {
                    let ends =
                        matches!(after.state, DriveRunState::Cancelled | DriveRunState::Done);
                    run_repo::set_state(tx, row.id, after.state, ends.then_some(now)).await?;
                }
                if let Some(keep) = after.keep_in_sync {
                    run_repo::set_keep(tx, row.id, keep).await?;
                }
                match run_repo::by_id(tx, row.id, false).await? {
                    Some(changed) => Ok(Acted::Done(Box::new(
                        run_repo::view_of(tx, &changed).await?,
                    ))),
                    None => Ok(Acted::NoRun),
                }
            })
            .await
            .map_err(|error| match error {
                // A done run brought back to syncing while another run became active.
                RunError::Closure(DbError::UniqueViolation { constraint })
                    if constraint.as_deref() == Some(ONE_ACTIVE) =>
                {
                    DriveImportError::StateConflict
                }
                other => unexpected(other),
            })?;
        match acted {
            Acted::Done(run) => {
                self.announce(account, &run).await;
                Ok(*run)
            }
            Acted::NoRun => Err(DriveImportError::NoRun),
            Acted::NotNow => Err(DriveImportError::StateConflict),
        }
    }

    async fn current(&self, principal: &Principal) -> Result<Option<DriveRun>, DriveImportError> {
        let account = principal.account_id;
        let row = self
            .db
            .run(
                Scope::Account(account),
                async |tx| match run_repo::current(tx, account, false).await? {
                    Some(row) => run_repo::view_of(tx, &row).await.map(Some),
                    None => Ok(None),
                },
            )
            .await
            .map_err(unexpected)?;
        Ok(row)
    }

    async fn folders(
        &self,
        principal: &Principal,
        parent: Option<&str>,
    ) -> Result<Vec<DriveFolderEntry>, DriveImportError> {
        let parent = parent.unwrap_or("root");
        if !is_drive_id(parent) {
            return Err(DriveImportError::FolderInvalid);
        }
        let token = self.token(principal.account_id).await?;
        match self.source.child_folders(&token, parent).await {
            Ok(items) => Ok(subfolders(items)),
            Err(GoogleError::NotFound | GoogleError::Refused(_)) => {
                Err(DriveImportError::FolderNotFound)
            }
            // A fresh token Google refuses: the grant is gone; the next start or job read marks it.
            Err(GoogleError::Unauthorized) => Err(DriveImportError::ReconnectNeeded),
            Err(GoogleError::Unavailable(_)) => Err(DriveImportError::ProviderUnavailable),
            Err(GoogleError::Unexpected(fault)) => Err(DriveImportError::Unexpected(fault)),
        }
    }
}

fn unexpected(error: RunError<DbError>) -> DriveImportError {
    match error {
        RunError::Closure(error) | RunError::Db(error) => {
            DriveImportError::Unexpected(Box::new(error))
        }
    }
}
