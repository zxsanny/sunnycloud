//! The statements of the Google Drive import (AZ-4723) on a run's stored plan (`google_drive_run_files`), on what
//! earlier runs copied (`google_drive_copies`) and the account erase of its four tables, each on the caller's
//! account-scoped transaction. Times are bound and read as microseconds since the epoch.

use std::collections::HashMap;

use contracts::ExistingFile;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use super::listing::Export;
use super::plan::Copied;
use super::run_repo::{signed, unknown, unsigned};

// A run paused while it was planned stays paused; a re-plan (AZ-4724) counts from the new plan.
const PLANNED: &str = "UPDATE google_drive_runs SET planned = true, \
     state = CASE WHEN state = 'planning' THEN 'running' ELSE state END, \
     files_total = $2, bytes_total = $3, free_bytes = $4, already_there = $5, skipped = $6, \
     files_done = 0, bytes_done = 0 WHERE id = $1";

const DELETE_PLAN: &str = "DELETE FROM google_drive_run_files WHERE run_id = $1";

const INSERT_FILES: &str = "INSERT INTO google_drive_run_files (run_id, account_id, ordinal, path, state, \
     skip_reason, parent_id, drive_id, export, size, mtime, md5, drive_size, replaces_node, replaces_revision, \
     drive_parent, drive_name) \
     SELECT $1, $2, u.ordinal, u.path, CASE WHEN u.skip_reason IS NULL THEN 'pending' ELSE 'skipped' END, \
     u.skip_reason, u.parent_id, u.drive_id, u.export, u.size, \
     'epoch'::timestamptz + u.mtime * interval '1 microsecond', u.md5, u.drive_size, u.replaces_node, \
     u.replaces_revision, u.drive_parent, u.drive_name \
     FROM UNNEST($3::int[], $4::text[], $5::text[], $6::uuid[], $7::text[], $8::text[], $9::bigint[], \
     $10::bigint[], $11::text[], $12::bigint[], $13::uuid[], $14::uuid[], $15::text[], $16::text[]) \
     AS u(ordinal, path, skip_reason, parent_id, drive_id, export, size, mtime, md5, drive_size, replaces_node, \
     replaces_revision, drive_parent, drive_name)";

const NEXT_FILE: &str = "SELECT ordinal, path, state, parent_id, drive_id, export, size, \
     (extract(epoch FROM mtime) * 1000000)::bigint, md5, drive_size, replaces_node, replaces_revision, \
     drive_parent, drive_name FROM google_drive_run_files WHERE run_id = $1 AND state IN ('pending', 'writing') \
     AND ordinal <> ALL($2::int[]) ORDER BY ordinal LIMIT 1";

const MARK_WRITING: &str = "UPDATE google_drive_run_files SET state = 'writing' \
     WHERE run_id = $1 AND ordinal = $2 AND state = 'pending'";

const FILE_DONE: &str = "UPDATE google_drive_run_files SET state = 'done' \
     WHERE run_id = $1 AND ordinal = $2 AND state IN ('pending', 'writing')";

const COUNT_DONE: &str = "UPDATE google_drive_runs SET files_done = files_done + 1, \
     bytes_done = bytes_done + $2 WHERE id = $1";

const FILE_SKIPPED: &str = "UPDATE google_drive_run_files SET state = 'skipped', skip_reason = $3 \
     WHERE run_id = $1 AND ordinal = $2 AND state IN ('pending', 'writing')";

const COUNT_SKIPPED: &str = "UPDATE google_drive_runs SET skipped = skipped + 1 WHERE id = $1";

const UPSERT_COPY: &str = "INSERT INTO google_drive_copies (account_id, drive_id, node_id, md5, modified, \
     drive_size, copied_at, drive_parent, drive_name) \
     VALUES ($1, $2, $3, $4, 'epoch'::timestamptz + $5::bigint * interval '1 microsecond', $6, \
     'epoch'::timestamptz + $7::bigint * interval '1 microsecond', $8, $9) \
     ON CONFLICT (account_id, drive_id) DO UPDATE SET node_id = EXCLUDED.node_id, md5 = EXCLUDED.md5, \
     modified = EXCLUDED.modified, drive_size = EXCLUDED.drive_size, copied_at = EXCLUDED.copied_at, \
     drive_parent = EXCLUDED.drive_parent, drive_name = EXCLUDED.drive_name";

const COPIES: &str = "SELECT drive_id, node_id, md5, (extract(epoch FROM modified) * 1000000)::bigint, drive_size, \
     drive_parent, drive_name FROM google_drive_copies WHERE account_id = $1";

// The copies of the files a sync's changes are about.
const COPIES_OF: &str = "SELECT drive_id, node_id, md5, (extract(epoch FROM modified) * 1000000)::bigint, \
     drive_size, drive_parent, drive_name FROM google_drive_copies WHERE account_id = $1 AND drive_id = ANY($2)";

// The account erase takes up to `$2` rows of each table in turn; a run goes once its files have.
const DELETE_FILES: &str = "WITH picked AS MATERIALIZED ( \
     SELECT run_id, ordinal FROM google_drive_run_files WHERE account_id = $1 LIMIT $2 FOR UPDATE) \
     DELETE FROM google_drive_run_files f USING picked WHERE f.run_id = picked.run_id AND f.ordinal = picked.ordinal";

const DELETE_COPIES: &str = "WITH picked AS MATERIALIZED ( \
     SELECT drive_id FROM google_drive_copies WHERE account_id = $1 LIMIT $2 FOR UPDATE) \
     DELETE FROM google_drive_copies c USING picked WHERE c.account_id = $1 AND c.drive_id = picked.drive_id";

const DELETE_FOLDERS: &str = "WITH picked AS MATERIALIZED ( \
     SELECT run_id, drive_id FROM google_drive_run_folders WHERE account_id = $1 LIMIT $2 FOR UPDATE) \
     DELETE FROM google_drive_run_folders m USING picked \
     WHERE m.run_id = picked.run_id AND m.drive_id = picked.drive_id";

const DELETE_RUNS: &str = "WITH picked AS MATERIALIZED ( \
     SELECT r.id FROM google_drive_runs r WHERE r.account_id = $1 \
     AND NOT EXISTS (SELECT 1 FROM google_drive_run_files f WHERE f.run_id = r.id) \
     AND NOT EXISTS (SELECT 1 FROM google_drive_run_folders m WHERE m.run_id = r.id) LIMIT $2 FOR UPDATE) \
     DELETE FROM google_drive_runs r USING picked WHERE r.id = picked.id";

const ACCOUNT_ROWS: &str = "SELECT (SELECT count(*) FROM google_drive_run_files WHERE account_id = $1) \
     + (SELECT count(*) FROM google_drive_copies WHERE account_id = $1) \
     + (SELECT count(*) FROM google_drive_run_folders WHERE account_id = $1) \
     + (SELECT count(*) FROM google_drive_runs WHERE account_id = $1)";

/// One row of a run's stored plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlanRow {
    File {
        path: String,
        parent_id: Uuid,
        drive_id: String,
        export: Option<Export>,
        size: u64,
        mtime: Timestamp,
        md5: Option<String>,
        drive_size: Option<u64>,
        replaces: Option<ExistingFile>,
        drive_parent: Option<String>,
        drive_name: String,
    },
    Skipped {
        path: String,
        reason: String,
    },
}

/// A file of the plan not yet done; `writing` when a copy of it had begun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenFile {
    pub ordinal: i32,
    pub path: Vec<String>,
    pub writing: bool,
    pub parent_id: Uuid,
    pub drive_id: String,
    pub export: Option<Export>,
    pub size: u64,
    pub mtime: Timestamp,
    pub md5: Option<String>,
    pub drive_size: Option<u64>,
    pub replaces: Option<ExistingFile>,
    pub drive_parent: Option<String>,
    pub drive_name: Option<String>,
}

/// The plan's totals, stored with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlanTotals {
    pub files: u64,
    pub bytes: u64,
    pub free: u64,
    pub already_there: u64,
    pub skipped: u64,
}

/// Stores the plan's rows in order and its totals, in place of an earlier plan of the run (a re-plan); the run
/// goes on to running (or stays paused).
pub(crate) async fn store_plan(
    tx: &mut DbTx,
    run: Uuid,
    account: Uuid,
    rows: &[PlanRow],
    totals: PlanTotals,
) -> Result<(), DbError> {
    sqlx::query(DELETE_PLAN)
        .bind(run)
        .execute(tx.conn())
        .await?;
    insert_rows(tx, run, account, 0, rows).await?;
    sqlx::query(PLANNED)
        .bind(run)
        .bind(signed(totals.files))
        .bind(signed(totals.bytes))
        .bind(signed(totals.free))
        .bind(signed(totals.already_there))
        .bind(signed(totals.skipped))
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Inserts `rows` with ordinals from `first`.
pub(crate) async fn insert_rows(
    tx: &mut DbTx,
    run: Uuid,
    account: Uuid,
    first: i32,
    rows: &[PlanRow],
) -> Result<(), DbError> {
    const CHUNK: usize = 1000;
    for (chunk_index, chunk) in rows.chunks(CHUNK).enumerate() {
        let mut columns = Columns::default();
        for (offset, row) in chunk.iter().enumerate() {
            let ordinal = i32::try_from(chunk_index * CHUNK + offset)
                .ok()
                .and_then(|offset| first.checked_add(offset))
                .ok_or_else(too_many)?;
            columns.push(ordinal, row);
        }
        sqlx::query(INSERT_FILES)
            .bind(run)
            .bind(account)
            .bind(&columns.ordinal)
            .bind(&columns.path)
            .bind(&columns.skip_reason)
            .bind(&columns.parent_id)
            .bind(&columns.drive_id)
            .bind(&columns.export)
            .bind(&columns.size)
            .bind(&columns.mtime)
            .bind(&columns.md5)
            .bind(&columns.drive_size)
            .bind(&columns.replaces_node)
            .bind(&columns.replaces_revision)
            .bind(&columns.drive_parent)
            .bind(&columns.drive_name)
            .execute(tx.conn())
            .await?;
    }
    Ok(())
}

/// The first file of `run` still to copy that is not one of `under_way`.
pub(crate) async fn next_file(
    tx: &mut DbTx,
    run: Uuid,
    under_way: &[i32],
) -> Result<Option<OpenFile>, DbError> {
    let Some(row) = sqlx::query(NEXT_FILE)
        .bind(run)
        .bind(under_way)
        .fetch_optional(tx.conn())
        .await?
    else {
        return Ok(None);
    };
    let path: String = row.try_get(1)?;
    let state: String = row.try_get(2)?;
    let export: Option<String> = row.try_get(5)?;
    let replaces_node: Option<Uuid> = row.try_get(10)?;
    let replaces_revision: Option<Uuid> = row.try_get(11)?;
    let parent_id: Option<Uuid> = row.try_get(3)?;
    let drive_id: Option<String> = row.try_get(4)?;
    let mtime: Option<i64> = row.try_get(7)?;
    let (Some(parent_id), Some(drive_id), Some(mtime)) = (parent_id, drive_id, mtime) else {
        return Err(DbError::Other(format!(
            "google_drive_run_files of run {run}: an open row without its file columns"
        )));
    };
    Ok(Some(OpenFile {
        ordinal: row.try_get(0)?,
        path: path.split('/').map(str::to_owned).collect(),
        writing: state == "writing",
        parent_id,
        drive_id,
        export: export.as_deref().map(export_of).transpose()?,
        size: unsigned(row.try_get(6)?),
        mtime: Timestamp::from_unix_micros(mtime),
        md5: row.try_get(8)?,
        drive_size: row.try_get::<Option<i64>, _>(9)?.map(unsigned),
        replaces: replaces_node
            .zip(replaces_revision)
            .map(|(node_id, revision_id)| ExistingFile {
                node_id,
                revision_id,
            }),
        drive_parent: row.try_get(12)?,
        drive_name: row.try_get(13)?,
    }))
}

pub(crate) async fn mark_writing(tx: &mut DbTx, run: Uuid, ordinal: i32) -> Result<(), DbError> {
    sqlx::query(MARK_WRITING)
        .bind(run)
        .bind(ordinal)
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// The file is copied (or its earlier copy landed): counted once, and what was copied is kept for the next run.
pub(crate) async fn file_done(
    tx: &mut DbTx,
    run: Uuid,
    account: Uuid,
    file: &OpenFile,
    copy: Option<(Uuid, Timestamp)>,
) -> Result<(), DbError> {
    let changed = sqlx::query(FILE_DONE)
        .bind(run)
        .bind(file.ordinal)
        .execute(tx.conn())
        .await?
        .rows_affected();
    if changed == 0 {
        return Ok(());
    }
    sqlx::query(COUNT_DONE)
        .bind(run)
        .bind(signed(file.size))
        .execute(tx.conn())
        .await?;
    if let Some((node, at)) = copy {
        sqlx::query(UPSERT_COPY)
            .bind(account)
            .bind(&file.drive_id)
            .bind(node)
            .bind(&file.md5)
            .bind(file.mtime.as_unix_micros())
            .bind(file.drive_size.map(signed))
            .bind(at.as_unix_micros())
            .bind(&file.drive_parent)
            .bind(&file.drive_name)
            .execute(tx.conn())
            .await?;
    }
    Ok(())
}

pub(crate) async fn file_skipped(
    tx: &mut DbTx,
    run: Uuid,
    ordinal: i32,
    reason: &str,
) -> Result<(), DbError> {
    let changed = sqlx::query(FILE_SKIPPED)
        .bind(run)
        .bind(ordinal)
        .bind(reason)
        .execute(tx.conn())
        .await?
        .rows_affected();
    if changed > 0 {
        sqlx::query(COUNT_SKIPPED)
            .bind(run)
            .execute(tx.conn())
            .await?;
    }
    Ok(())
}

/// What earlier runs copied, by Google's file id.
pub(crate) async fn copies(
    tx: &mut DbTx,
    account: Uuid,
) -> Result<HashMap<String, Copied>, DbError> {
    let rows = sqlx::query(COPIES)
        .bind(account)
        .fetch_all(tx.conn())
        .await?;
    copied(rows)
}

/// The copy records of the Drive files `ids`.
pub(crate) async fn copies_of(
    tx: &mut DbTx,
    account: Uuid,
    ids: &[&str],
) -> Result<HashMap<String, Copied>, DbError> {
    let rows = sqlx::query(COPIES_OF)
        .bind(account)
        .bind(ids)
        .fetch_all(tx.conn())
        .await?;
    copied(rows)
}

fn copied(rows: Vec<PgRow>) -> Result<HashMap<String, Copied>, DbError> {
    let mut copies = HashMap::with_capacity(rows.len());
    for row in rows {
        copies.insert(
            row.try_get(0)?,
            Copied {
                node_id: row.try_get(1)?,
                md5: row.try_get(2)?,
                modified: Timestamp::from_unix_micros(row.try_get(3)?),
                drive_size: row.try_get::<Option<i64>, _>(4)?.map(unsigned),
                drive_parent: row.try_get(5)?,
                drive_name: row.try_get(6)?,
            },
        );
    }
    Ok(copies)
}

/// The account erase: up to `limit` rows, run files first, then copies, folder maps, then the runs left without
/// either; returns the rows deleted.
pub(crate) async fn delete_account(
    tx: &mut DbTx,
    account: Uuid,
    limit: i64,
) -> Result<u64, DbError> {
    let mut deleted = 0;
    for statement in [DELETE_FILES, DELETE_COPIES, DELETE_FOLDERS, DELETE_RUNS] {
        let left = limit.saturating_sub(signed(deleted));
        if left <= 0 {
            break;
        }
        deleted += sqlx::query(statement)
            .bind(account)
            .bind(left)
            .execute(tx.conn())
            .await?
            .rows_affected();
    }
    Ok(deleted)
}

/// The account's rows in the four tables.
pub(crate) async fn account_rows(tx: &mut DbTx, account: Uuid) -> Result<i64, DbError> {
    let count: i64 = sqlx::query_scalar(ACCOUNT_ROWS)
        .bind(account)
        .fetch_one(tx.conn())
        .await?;
    Ok(count)
}

#[derive(Default)]
struct Columns {
    ordinal: Vec<i32>,
    path: Vec<String>,
    skip_reason: Vec<Option<String>>,
    parent_id: Vec<Option<Uuid>>,
    drive_id: Vec<Option<String>>,
    export: Vec<Option<String>>,
    size: Vec<i64>,
    mtime: Vec<Option<i64>>,
    md5: Vec<Option<String>>,
    drive_size: Vec<Option<i64>>,
    replaces_node: Vec<Option<Uuid>>,
    replaces_revision: Vec<Option<Uuid>>,
    drive_parent: Vec<Option<String>>,
    drive_name: Vec<Option<String>>,
}

impl Columns {
    fn push(&mut self, ordinal: i32, row: &PlanRow) {
        self.ordinal.push(ordinal);
        match row {
            PlanRow::File {
                path,
                parent_id,
                drive_id,
                export,
                size,
                mtime,
                md5,
                drive_size,
                replaces,
                drive_parent,
                drive_name,
            } => {
                self.path.push(path.clone());
                self.skip_reason.push(None);
                self.parent_id.push(Some(*parent_id));
                self.drive_id.push(Some(drive_id.clone()));
                self.export
                    .push(export.map(|export| export.extension().to_owned()));
                self.size.push(signed(*size));
                self.mtime.push(Some(mtime.as_unix_micros()));
                self.md5.push(md5.clone());
                self.drive_size.push(drive_size.map(signed));
                self.replaces_node
                    .push(replaces.map(|existing| existing.node_id));
                self.replaces_revision
                    .push(replaces.map(|existing| existing.revision_id));
                self.drive_parent.push(drive_parent.clone());
                self.drive_name.push(Some(drive_name.clone()));
            }
            PlanRow::Skipped { path, reason } => {
                self.path.push(path.clone());
                self.skip_reason.push(Some(reason.clone()));
                self.parent_id.push(None);
                self.drive_id.push(None);
                self.export.push(None);
                self.size.push(0);
                self.mtime.push(None);
                self.md5.push(None);
                self.drive_size.push(None);
                self.replaces_node.push(None);
                self.replaces_revision.push(None);
                self.drive_parent.push(None);
                self.drive_name.push(None);
            }
        }
    }
}

fn export_of(text: &str) -> Result<Export, DbError> {
    Ok(match text {
        "docx" => Export::Docx,
        "xlsx" => Export::Xlsx,
        "pptx" => Export::Pptx,
        "png" => Export::Png,
        other => return Err(unknown("export", other)),
    })
}

fn too_many() -> DbError {
    DbError::Other("google drive import: more plan rows than an integer ordinal holds".to_owned())
}
