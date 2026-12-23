//! The planning part of the Google Drive import job (AZ-4723): the Drive listed page by page (the claim renewed after
//! each page), planned against the target with what earlier runs copied, the space checked, the folders created and
//! the plan stored, unless the person cancelled meanwhile. Drive's change token is taken before the listing, so
//! "Keep in sync" (AZ-4724) misses nothing that changes during the run; it is stored with the plan and the run's
//! folder map. A syncing run planned again goes the same way.

use std::collections::HashSet;
use std::sync::Arc;

use contracts::{DriveRunFailure, DriveRunState, SourcePath};
use sc_observability::log_warn;

use super::ceiling::{Gathered, Overrun};
use super::file_repo::{self, PlanRow, PlanTotals};
use super::google::GoogleError;
use super::job::{DriveImportJob, Stop, google_stop, import_stop};
use super::listing::{DriveItem, drive_entries};
use super::plan::plan_drive;
use super::run_repo::{self, RunRow};
use super::skip_text;
use super::sync::folder_map;
use super::sync_repo;
use crate::import::plan::check_target;
use crate::import::target_levels;

/// What planning reads of Google: the change token taken first, the root's id and the items.
struct Listed {
    start: String,
    root: String,
    items: Vec<DriveItem>,
}

impl DriveImportJob {
    async fn list(&self, run: &RunRow) -> Result<Listed, Stop> {
        let account = run.account_id;
        let mut token = None;
        let source = Arc::clone(&self.source);
        let start = self
            .with_token(account, &mut token, |held| {
                let source = Arc::clone(&source);
                async move {
                    let result = source.start_token(&held).await;
                    (held, result)
                }
            })
            .await?
            .map_err(listing_stop)?;
        let root = self
            .with_token(account, &mut token, |held| {
                let source = Arc::clone(&source);
                async move {
                    let result = source.root_id(&held).await;
                    (held, result)
                }
            })
            .await?
            .map_err(listing_stop)?;
        let mut items = Gathered::new();
        let mut page: Option<String> = None;
        loop {
            let asked = page.clone();
            let (listed, next) = self
                .with_token(account, &mut token, |held| {
                    let source = Arc::clone(&source);
                    let asked = asked.clone();
                    async move {
                        let result = source.list_page(&held, asked.as_deref()).await;
                        (held, result)
                    }
                })
                .await?
                .map_err(listing_stop)?;
            items
                .add(page.as_deref(), listed, next.as_deref())
                .map_err(overrun_stop)?;
            let until = self.lease_end();
            self.in_account(account, async |tx| run_repo::renew(tx, run.id, until).await)
                .await?;
            match next {
                Some(next) => page = Some(next),
                None => {
                    let items = items.into_items();
                    return Ok(Listed { start, root, items });
                }
            }
        }
    }

    /// Lists, plans, checks the space, creates the folders and stores the plan.
    pub(super) async fn plan(&self, run: &RunRow) -> Stop {
        match self.try_plan(run).await {
            Ok(()) => Stop::Settled,
            Err(stop) => stop,
        }
    }

    async fn try_plan(&self, run: &RunRow) -> Result<(), Stop> {
        let account = run.account_id;
        let listed = self.list(run).await?;
        let listing = drive_entries(&listed.items, &listed.root, &run.choices);
        let levels = target_levels(&run.choices.target).map_err(import_stop)?;
        let (found, target_id) = self
            .folders
            .find_target(account, &levels)
            .await
            .map_err(import_stop)?;
        check_target(&run.choices.target, &found).map_err(import_stop)?;
        let existing = self
            .folders
            .existing_tree(account, target_id, &listing.entries)
            .await
            .map_err(import_stop)?;
        let space = self.folders.space(account).await.map_err(import_stop)?;
        let copies = self
            .in_account(account, async |tx| file_repo::copies(tx, account).await)
            .await?;
        let plan = plan_drive(levels, &listing, &copies, &existing, space).map_err(import_stop)?;
        // Cancelled while it was listed: nothing is created.
        let state = self
            .in_account(account, async |tx| run_repo::by_id(tx, run.id, false).await)
            .await?
            .map(|row| row.state);
        if !matches!(state, Some(DriveRunState::Planning | DriveRunState::Paused)) {
            return Err(Stop::Settled);
        }
        let (ready, ids) = self
            .folders
            .prepare_ids(account, &plan)
            .await
            .map_err(import_stop)?;
        let skipped: HashSet<&SourcePath> =
            plan.skipped.iter().map(|skipped| &skipped.path).collect();
        let map = folder_map(&listing, &existing, &ids, &skipped);
        let mut rows = Vec::with_capacity(ready.len() + plan.skipped.len());
        for file in ready {
            let Some(drive) = listing.files.get(&file.path) else {
                return Err(Stop::Fault(
                    format!("planned file {} is not in the listing", rows.len()).into(),
                ));
            };
            rows.push(PlanRow::File {
                path: file.path.join("/"),
                parent_id: file.parent_id,
                drive_id: drive.id.clone(),
                export: drive.export,
                size: file.size,
                mtime: file.mtime,
                md5: drive.md5.clone(),
                drive_size: drive.drive_size,
                replaces: file.existing,
                drive_parent: drive.parent.clone(),
                drive_name: drive.name.clone(),
            });
        }
        for skipped in &plan.skipped {
            rows.push(PlanRow::Skipped {
                path: skipped.path.join("/"),
                reason: skip_text(&skipped.reason),
            });
        }
        let free = u64::try_from(space.limit.saturating_sub(space.used)).unwrap_or(0);
        let totals = PlanTotals {
            files: plan.files.len() as u64,
            bytes: plan.new_bytes,
            free,
            already_there: plan.already_there,
            skipped: plan.skipped.len() as u64,
        };
        self.in_account(account, async |tx| {
            let locked = run_repo::by_id(tx, run.id, true).await?;
            if matches!(
                locked.map(|row| row.state),
                Some(DriveRunState::Planning | DriveRunState::Paused)
            ) {
                file_repo::store_plan(tx, run.id, account, &rows, totals).await?;
                sync_repo::store_map(tx, run.id, account, &map).await?;
                run_repo::set_token(tx, run.id, &listed.start).await?;
            }
            Ok(())
        })
        .await
    }
}

/// A list with no end is an answer the server does not read.
fn overrun_stop(overrun: Overrun) -> Stop {
    match overrun {
        Overrun::TooLarge => {
            log_warn!("google drive import: the drive is larger than one listing takes");
            Stop::Failed(DriveRunFailure::DriveTooLarge)
        }
        Overrun::SamePage => {
            log_warn!("google drive import: google names the page just read as the next one");
            Stop::Failed(DriveRunFailure::ListingRefused)
        }
    }
}

/// Why a listing stops: Google busy waits for the next cycle; a refusal or an answer the server does not read ends
/// the run, which would otherwise list the whole Drive again every cycle and never get further.
fn listing_stop(error: GoogleError) -> Stop {
    match error {
        GoogleError::Refused(_) | GoogleError::NotFound | GoogleError::Unexpected(_) => {
            log_warn!(
                "google drive import: google refused the listing",
                err = &error
            );
            Stop::Failed(DriveRunFailure::ListingRefused)
        }
        other => google_stop(other),
    }
}
