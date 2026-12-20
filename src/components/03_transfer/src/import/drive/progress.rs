//! The progress announcements of the Google Drive import (AZ-4725, contract `google_drive_import.md` rule 11). After
//! the commit that changed a run, the service (the person's start and actions) and the job (its own steps, and about
//! once a second while it copies) read the run and announce the whole picture through `DriveImportNotifier` (05's
//! `InProcessDriveImportNotifier` in the server); 11's sockets keep their own account's.

use std::time::Duration;

use contracts::{
    DRIVE_PROGRESS_SKIPPED_MAX, DriveImportNotifier, DriveImportProgress, DriveRun, DriveRunState,
    DriveSkippedFile,
};
use sc_clock::MonotonicInstant;
use sc_db::{Db, DbError, Scope};
use sc_observability::log_warn;
use uuid::Uuid;

use super::run_repo;

/// At most one progress announcement per `every` while a run copies; a state change does not wait for it.
pub(super) struct Pace {
    every: Duration,
    last: Option<MonotonicInstant>,
}

impl Pace {
    pub(super) fn new(every: Duration) -> Self {
        Pace { every, last: None }
    }

    /// Whether an announcement is due at `now`; when it is, `now` becomes the last one.
    pub(super) fn due(&mut self, now: MonotonicInstant) -> bool {
        let due = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= self.every);
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// The copy this time the job took the run up: the run's `bytes_done` when it began, and the time since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Copying {
    pub bytes_then: u64,
    pub elapsed: Duration,
}

/// The rest of the run's bytes at the pace of the copy since `copying` began; `None` before a byte was copied or
/// time passed.
pub(super) fn time_left(run: &DriveRun, copying: Copying) -> Option<Duration> {
    let copied = run.bytes_done.saturating_sub(copying.bytes_then);
    if copied == 0 || copying.elapsed.is_zero() {
        return None;
    }
    let rest = u128::from(run.bytes_total.saturating_sub(run.bytes_done));
    let micros = rest * copying.elapsed.as_micros() / u128::from(copied);
    Some(Duration::from_micros(
        u64::try_from(micros).unwrap_or(u64::MAX),
    ))
}

/// What the person's pages are told of `run`: the counts, the time left while it copies, and the first skipped
/// files with their reasons.
pub(super) fn progress_of(
    account: Uuid,
    run: &DriveRun,
    first_skipped: Vec<DriveSkippedFile>,
    copying: Option<Copying>,
) -> DriveImportProgress {
    let time_left = copying
        .filter(|_| run.state == DriveRunState::Running)
        .and_then(|copying| time_left(run, copying));
    DriveImportProgress {
        account,
        run: run.id,
        state: run.state,
        failure: run.failure.clone(),
        files_total: run.files_total,
        files_done: run.files_done,
        bytes_total: run.bytes_total,
        bytes_done: run.bytes_done,
        time_left,
        skipped: run.skipped,
        first_skipped,
    }
}

/// Reads `run` and announces where it stands, unless it is still in `unless` (the job's state before its step).
/// Best effort: a read that fails is logged and the work goes on; the next announcement is the whole picture.
pub(super) async fn announce(
    db: &Db,
    notifier: &dyn DriveImportNotifier,
    account: Uuid,
    run: Uuid,
    copying: Option<Copying>,
    unless: Option<DriveRunState>,
) {
    let read = db
        .run(Scope::Account(account), async |tx| {
            let Some(row) = run_repo::by_id(tx, run, false).await? else {
                return Ok::<_, DbError>(None);
            };
            if Some(row.state) == unless {
                return Ok(None);
            }
            let skipped = run_repo::first_skipped(tx, run, DRIVE_PROGRESS_SKIPPED_MAX).await?;
            Ok(Some((row.view(), skipped)))
        })
        .await;
    match read {
        Ok(Some((view, skipped))) => notifier.notify(progress_of(account, &view, skipped, copying)),
        Ok(None) => {}
        Err(error) => log_warn!(
            "google drive import: the run's progress was not announced",
            account_id = account,
            err = &error
        ),
    }
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
