//! The statements of the Google Drive import (AZ-4723) on `google_drive_runs`, each on the caller's account-scoped
//! transaction; a run's files and the copies are in `super::file_repo`, its folder map in `super::sync_repo`, the
//! job's claim across accounts in `crate::janitor_repo`. Times are bound and read as microseconds since the epoch.

use contracts::{
    DRIVE_PROGRESS_SKIPPED_MAX, DriveImportChoices, DriveRun, DriveRunFailure, DriveRunState,
    DriveSkippedFile,
};
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sqlx::Row;
use uuid::Uuid;

/// The row of a run, from `started_at`'s microseconds on.
macro_rules! run_columns {
    () => {
        "id, account_id, state, planned, failure, folders, include_shared, target, files_total, bytes_total, \
         free_bytes, files_done, bytes_done, already_there, skipped, \
         (extract(epoch FROM started_at) * 1000000)::bigint, (extract(epoch FROM finished_at) * 1000000)::bigint, \
         keep_in_sync, change_token"
    };
}

// The first skipped files of a run in plan order, through the partial index on skipped rows (AZ-4725).
const FIRST_SKIPPED: &str = "SELECT path, skip_reason FROM google_drive_run_files \
     WHERE run_id = $1 AND state = 'skipped' ORDER BY ordinal LIMIT $2";

const INSERT_RUN: &str = "INSERT INTO google_drive_runs (id, account_id, state, planned, failure, folders, \
     include_shared, target, files_total, bytes_total, free_bytes, files_done, bytes_done, already_there, skipped, \
     started_at, finished_at, lease_until, keep_in_sync) \
     VALUES ($1, $2, 'planning', false, NULL, $3, $4, $5, 0, 0, NULL, 0, 0, 0, 0, \
     'epoch'::timestamptz + $6::bigint * interval '1 microsecond', NULL, NULL, $7)";

const CURRENT: &str = concat!(
    "SELECT ",
    run_columns!(),
    " FROM google_drive_runs WHERE account_id = $1 \
     ORDER BY state IN ('planning', 'running', 'paused', 'syncing') DESC, started_at DESC, id DESC LIMIT 1"
);

const CURRENT_FOR_UPDATE: &str = concat!(
    "SELECT ",
    run_columns!(),
    " FROM google_drive_runs WHERE account_id = $1 \
     ORDER BY state IN ('planning', 'running', 'paused', 'syncing') DESC, started_at DESC, id DESC LIMIT 1 FOR UPDATE"
);

const BY_ID: &str = concat!(
    "SELECT ",
    run_columns!(),
    " FROM google_drive_runs WHERE id = $1"
);

const BY_ID_FOR_UPDATE: &str = concat!(
    "SELECT ",
    run_columns!(),
    " FROM google_drive_runs WHERE id = $1 FOR UPDATE"
);

// A finished run gets its time; a run that goes on keeps none.
const SET_STATE: &str = "UPDATE google_drive_runs SET state = $2, \
     finished_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' WHERE id = $1";

const FAIL: &str = "UPDATE google_drive_runs SET state = 'failed', failure = $2, \
     finished_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state IN ('planning', 'running', 'paused', 'syncing')";

// The space check's refusal keeps both numbers.
const FAIL_NO_SPACE: &str = "UPDATE google_drive_runs SET state = 'failed', failure = 'no_space', \
     bytes_total = $3, free_bytes = $4, \
     finished_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state IN ('planning', 'paused')";

// After the last file with "Keep in sync" on, or the person's `sync_on` on a done run (AZ-4724).
const TO_SYNCING: &str = "UPDATE google_drive_runs SET state = 'syncing', finished_at = NULL, \
     sync_due_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1";

// A sync read the change list up to the token `$2`.
const SYNCED: &str = "UPDATE google_drive_runs SET change_token = $2, \
     sync_due_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' WHERE id = $1";

// Google was busy: the next read waits the interval rather than the next cycle.
const SYNC_LATER: &str = "UPDATE google_drive_runs \
     SET sync_due_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state = 'syncing'";

// Google refused the token, or a folder new to the run appeared: the run is listed and planned again.
const REPLAN: &str = "UPDATE google_drive_runs SET state = 'planning', planned = false \
     WHERE id = $1 AND state = 'syncing'";

const SET_TOKEN: &str = "UPDATE google_drive_runs SET change_token = $2 WHERE id = $1";

const SET_KEEP: &str = "UPDATE google_drive_runs SET keep_in_sync = $2 WHERE id = $1";

const RENEW: &str = "UPDATE google_drive_runs \
     SET lease_until = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1";

/// The constraint that keeps one active run per account.
pub(crate) const ONE_ACTIVE: &str = "google_drive_runs_one_active_idx";

/// A run as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub state: DriveRunState,
    pub planned: bool,
    pub failure: Option<DriveRunFailure>,
    pub choices: DriveImportChoices,
    pub files_total: i64,
    pub bytes_total: i64,
    pub free_bytes: Option<i64>,
    pub files_done: i64,
    pub bytes_done: i64,
    pub already_there: i64,
    pub skipped: i64,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    /// Drive's change token, taken when the run was last planned (AZ-4724).
    pub change_token: Option<String>,
}

impl RunRow {
    /// The run as the person sees it, with its first skipped files ([`first_skipped`]).
    pub(crate) fn view(&self, first_skipped: Vec<DriveSkippedFile>) -> DriveRun {
        let count = |value: i64| u64::try_from(value).unwrap_or(0);
        let failure = match &self.failure {
            Some(DriveRunFailure::NoSpace { .. }) => Some(DriveRunFailure::NoSpace {
                needed: count(self.bytes_total),
                free: self.free_bytes.map(count).unwrap_or(0),
            }),
            other => other.clone(),
        };
        DriveRun {
            id: self.id,
            state: self.state,
            failure,
            choices: self.choices.clone(),
            files_total: count(self.files_total),
            bytes_total: count(self.bytes_total),
            free_bytes: self.free_bytes.map(count),
            files_done: count(self.files_done),
            bytes_done: count(self.bytes_done),
            already_there: count(self.already_there),
            skipped: count(self.skipped),
            first_skipped,
            started_at: self.started_at,
            finished_at: self.finished_at,
        }
    }
}

pub(crate) async fn insert_run(
    tx: &mut DbTx,
    id: Uuid,
    account: Uuid,
    choices: &DriveImportChoices,
    started_at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query(INSERT_RUN)
        .bind(id)
        .bind(account)
        .bind(&choices.folders)
        .bind(choices.include_shared)
        .bind(&choices.target)
        .bind(started_at.as_unix_micros())
        .bind(choices.keep_in_sync)
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// The account's active run, else its latest; `lock` takes its row lock.
pub(crate) async fn current(
    tx: &mut DbTx,
    account: Uuid,
    lock: bool,
) -> Result<Option<RunRow>, DbError> {
    let statement = if lock { CURRENT_FOR_UPDATE } else { CURRENT };
    let row = sqlx::query(statement)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?;
    row.map(|row| run_row(&row)).transpose()
}

pub(crate) async fn by_id(tx: &mut DbTx, run: Uuid, lock: bool) -> Result<Option<RunRow>, DbError> {
    let statement = if lock { BY_ID_FOR_UPDATE } else { BY_ID };
    let row = sqlx::query(statement)
        .bind(run)
        .fetch_optional(tx.conn())
        .await?;
    row.map(|row| run_row(&row)).transpose()
}

/// Sets the state; `finished_at` for a state that ends the run.
pub(crate) async fn set_state(
    tx: &mut DbTx,
    run: Uuid,
    state: DriveRunState,
    finished_at: Option<Timestamp>,
) -> Result<(), DbError> {
    sqlx::query(SET_STATE)
        .bind(run)
        .bind(state_text(state))
        .bind(finished_at.map(Timestamp::as_unix_micros))
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Ends an active run with `failure`; a run that ended meanwhile keeps its end.
pub(crate) async fn fail(
    tx: &mut DbTx,
    run: Uuid,
    failure: &DriveRunFailure,
    at: Timestamp,
) -> Result<(), DbError> {
    match failure {
        DriveRunFailure::NoSpace { needed, free } => {
            sqlx::query(FAIL_NO_SPACE)
                .bind(run)
                .bind(at.as_unix_micros())
                .bind(signed(*needed))
                .bind(signed(*free))
                .execute(tx.conn())
                .await?;
        }
        other => {
            sqlx::query(FAIL)
                .bind(run)
                .bind(failure_text(other))
                .bind(at.as_unix_micros())
                .execute(tx.conn())
                .await?;
        }
    }
    Ok(())
}

/// The run follows Drive's change list from now on; it next reads it at `due`.
pub(crate) async fn to_syncing(tx: &mut DbTx, run: Uuid, due: Timestamp) -> Result<(), DbError> {
    sqlx::query(TO_SYNCING)
        .bind(run)
        .bind(due.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// The change list was read up to `token`; the next read is at `due`.
pub(crate) async fn synced(
    tx: &mut DbTx,
    run: Uuid,
    token: &str,
    due: Timestamp,
) -> Result<(), DbError> {
    sqlx::query(SYNCED)
        .bind(run)
        .bind(token)
        .bind(due.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// A syncing run reads the change list again at `due`, its token unchanged.
pub(crate) async fn sync_later(tx: &mut DbTx, run: Uuid, due: Timestamp) -> Result<(), DbError> {
    sqlx::query(SYNC_LATER)
        .bind(run)
        .bind(due.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// A syncing run is planned again by the next cycle.
pub(crate) async fn replan(tx: &mut DbTx, run: Uuid) -> Result<(), DbError> {
    sqlx::query(REPLAN).bind(run).execute(tx.conn()).await?;
    Ok(())
}

pub(crate) async fn set_token(tx: &mut DbTx, run: Uuid, token: &str) -> Result<(), DbError> {
    sqlx::query(SET_TOKEN)
        .bind(run)
        .bind(token)
        .execute(tx.conn())
        .await?;
    Ok(())
}

pub(crate) async fn set_keep(tx: &mut DbTx, run: Uuid, keep: bool) -> Result<(), DbError> {
    sqlx::query(SET_KEEP)
        .bind(run)
        .bind(keep)
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Sets the claim's end: later to renew it, now to hand the run to the next cycle.
pub(crate) async fn renew(tx: &mut DbTx, run: Uuid, until: Timestamp) -> Result<(), DbError> {
    sqlx::query(RENEW)
        .bind(run)
        .bind(until.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(())
}

fn run_row(row: &sqlx::postgres::PgRow) -> Result<RunRow, DbError> {
    let state: String = row.try_get(2)?;
    let failure: Option<String> = row.try_get(4)?;
    let finished_at: Option<i64> = row.try_get(16)?;
    Ok(RunRow {
        id: row.try_get(0)?,
        account_id: row.try_get(1)?,
        state: state_of(&state)?,
        planned: row.try_get(3)?,
        failure: failure.as_deref().map(failure_of).transpose()?,
        choices: DriveImportChoices {
            folders: row.try_get(5)?,
            include_shared: row.try_get(6)?,
            target: row.try_get(7)?,
            keep_in_sync: row.try_get(17)?,
        },
        files_total: row.try_get(8)?,
        bytes_total: row.try_get(9)?,
        free_bytes: row.try_get(10)?,
        files_done: row.try_get(11)?,
        bytes_done: row.try_get(12)?,
        already_there: row.try_get(13)?,
        skipped: row.try_get(14)?,
        started_at: Timestamp::from_unix_micros(row.try_get(15)?),
        finished_at: finished_at.map(Timestamp::from_unix_micros),
        change_token: row.try_get(18)?,
    })
}

pub(crate) fn state_text(state: DriveRunState) -> &'static str {
    match state {
        DriveRunState::Planning => "planning",
        DriveRunState::Running => "running",
        DriveRunState::Paused => "paused",
        DriveRunState::Syncing => "syncing",
        DriveRunState::Done => "done",
        DriveRunState::Cancelled => "cancelled",
        DriveRunState::Failed => "failed",
    }
}

fn state_of(text: &str) -> Result<DriveRunState, DbError> {
    Ok(match text {
        "planning" => DriveRunState::Planning,
        "running" => DriveRunState::Running,
        "paused" => DriveRunState::Paused,
        "syncing" => DriveRunState::Syncing,
        "done" => DriveRunState::Done,
        "cancelled" => DriveRunState::Cancelled,
        "failed" => DriveRunState::Failed,
        other => return Err(unknown("state", other)),
    })
}

fn failure_text(failure: &DriveRunFailure) -> &'static str {
    match failure {
        DriveRunFailure::NoSpace { .. } => "no_space",
        DriveRunFailure::QuotaExceeded => "quota_exceeded",
        DriveRunFailure::StorageFull => "storage_full",
        DriveRunFailure::ReconnectNeeded => "reconnect_needed",
        DriveRunFailure::Disconnected => "disconnected",
        DriveRunFailure::TargetInVault => "target_in_vault",
        DriveRunFailure::TargetNotAFolder => "target_not_a_folder",
        DriveRunFailure::TreeChanged => "tree_changed",
        DriveRunFailure::AccountNotActive => "account_not_active",
        DriveRunFailure::ListingRefused => "listing_refused",
        DriveRunFailure::DriveTooLarge => "drive_too_large",
    }
}

/// The numbers of `no_space` are filled in by [`RunRow::view`].
fn failure_of(text: &str) -> Result<DriveRunFailure, DbError> {
    Ok(match text {
        "no_space" => DriveRunFailure::NoSpace { needed: 0, free: 0 },
        "quota_exceeded" => DriveRunFailure::QuotaExceeded,
        "storage_full" => DriveRunFailure::StorageFull,
        "reconnect_needed" => DriveRunFailure::ReconnectNeeded,
        "disconnected" => DriveRunFailure::Disconnected,
        "target_in_vault" => DriveRunFailure::TargetInVault,
        "target_not_a_folder" => DriveRunFailure::TargetNotAFolder,
        "tree_changed" => DriveRunFailure::TreeChanged,
        "account_not_active" => DriveRunFailure::AccountNotActive,
        "listing_refused" => DriveRunFailure::ListingRefused,
        "drive_too_large" => DriveRunFailure::DriveTooLarge,
        other => return Err(unknown("failure", other)),
    })
}

pub(super) fn unknown(column: &str, value: &str) -> DbError {
    DbError::Other(format!("google drive import: unknown {column} `{value}`"))
}

pub(super) fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

pub(super) fn unsigned(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// `row` as the person sees it: its view with the first skipped files.
pub(crate) async fn view_of(tx: &mut DbTx, row: &RunRow) -> Result<DriveRun, DbError> {
    let skipped = first_skipped(tx, row.id, DRIVE_PROGRESS_SKIPPED_MAX).await?;
    Ok(row.view(skipped))
}

/// The first `limit` skipped files of `run`, in plan order.
pub(crate) async fn first_skipped(
    tx: &mut DbTx,
    run: Uuid,
    limit: usize,
) -> Result<Vec<DriveSkippedFile>, DbError> {
    let rows = sqlx::query(FIRST_SKIPPED)
        .bind(run)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(tx.conn())
        .await?;
    rows.iter()
        .map(|row| -> Result<DriveSkippedFile, DbError> {
            Ok(DriveSkippedFile {
                path: row.try_get(0)?,
                reason: row.try_get(1)?,
            })
        })
        .collect()
}
