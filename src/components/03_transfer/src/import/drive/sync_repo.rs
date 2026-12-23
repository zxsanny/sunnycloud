//! The statements of "Keep in sync" (AZ-4724) on the caller's account-scoped transaction: a run's folder map
//! (`google_drive_run_folders`), the Drive place kept with a copy (`google_drive_copies`), and the files a sync
//! adds to the run's stored plan.

use std::collections::HashMap;

use sc_db::{DbError, DbTx};
use sqlx::Row;
use uuid::Uuid;

use super::file_repo::{PlanRow, insert_rows};
use super::run_repo::signed;
use super::sync::{DrivePlace, MapFolder};

const DELETE_MAP: &str = "DELETE FROM google_drive_run_folders WHERE run_id = $1";

const UPSERT_MAP: &str = "INSERT INTO google_drive_run_folders (run_id, account_id, drive_id, drive_parent, \
     drive_name, node_id) \
     SELECT $1, $2, u.drive_id, u.drive_parent, u.drive_name, u.node_id \
     FROM UNNEST($3::text[], $4::text[], $5::text[], $6::uuid[]) AS u(drive_id, drive_parent, drive_name, node_id) \
     ON CONFLICT (run_id, drive_id) DO UPDATE SET drive_parent = EXCLUDED.drive_parent, \
     drive_name = EXCLUDED.drive_name, node_id = COALESCE(EXCLUDED.node_id, google_drive_run_folders.node_id)";

const MAP: &str = "SELECT drive_id, drive_parent, drive_name, node_id FROM google_drive_run_folders \
     WHERE run_id = $1";

const COPY_PLACE: &str = "UPDATE google_drive_copies SET drive_parent = $3, drive_name = $4 \
     WHERE account_id = $1 AND drive_id = $2";

const NEXT_ORDINAL: &str =
    "SELECT COALESCE(max(ordinal) + 1, 0) FROM google_drive_run_files WHERE run_id = $1";

// Files to copy put the run back to running; skipped ones are only counted.
const QUEUED: &str = "UPDATE google_drive_runs SET \
     state = CASE WHEN $2 > 0 THEN 'running' ELSE state END, \
     files_total = files_total + $2, bytes_total = bytes_total + $3, skipped = skipped + $4 WHERE id = $1";

/// Replaces the run's folder map with `rows` (after a plan).
pub(crate) async fn store_map(
    tx: &mut DbTx,
    run: Uuid,
    account: Uuid,
    rows: &[(String, MapFolder)],
) -> Result<(), DbError> {
    sqlx::query(DELETE_MAP).bind(run).execute(tx.conn()).await?;
    upsert(tx, run, account, rows).await
}

/// Writes `rows` into the run's folder map; a row with no folder here keeps the one it has.
pub(crate) async fn upsert(
    tx: &mut DbTx,
    run: Uuid,
    account: Uuid,
    rows: &[(String, MapFolder)],
) -> Result<(), DbError> {
    for chunk in rows.chunks(1000) {
        let ids: Vec<&str> = chunk.iter().map(|(id, _)| id.as_str()).collect();
        let parents: Vec<Option<&str>> = chunk
            .iter()
            .map(|(_, folder)| folder.parent.as_deref())
            .collect();
        let names: Vec<&str> = chunk
            .iter()
            .map(|(_, folder)| folder.name.as_str())
            .collect();
        let nodes: Vec<Option<Uuid>> = chunk.iter().map(|(_, folder)| folder.node).collect();
        sqlx::query(UPSERT_MAP)
            .bind(run)
            .bind(account)
            .bind(&ids)
            .bind(&parents)
            .bind(&names)
            .bind(&nodes)
            .execute(tx.conn())
            .await?;
    }
    Ok(())
}

pub(crate) async fn map(tx: &mut DbTx, run: Uuid) -> Result<HashMap<String, MapFolder>, DbError> {
    let rows = sqlx::query(MAP).bind(run).fetch_all(tx.conn()).await?;
    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        let folder = MapFolder {
            parent: row.try_get(1)?,
            name: row.try_get(2)?,
            node: row.try_get(3)?,
        };
        map.insert(row.try_get(0)?, folder);
    }
    Ok(map)
}

/// Copies moved here after Drive moved their files: the place to compare next time.
pub(crate) async fn copy_places(
    tx: &mut DbTx,
    account: Uuid,
    places: &[DrivePlace],
) -> Result<(), DbError> {
    for place in places {
        sqlx::query(COPY_PLACE)
            .bind(account)
            .bind(&place.id)
            .bind(&place.parent)
            .bind(&place.name)
            .execute(tx.conn())
            .await?;
    }
    Ok(())
}

/// Adds a sync's rows after the run's last one and counts them; files to copy put the run back to running.
pub(crate) async fn queue(
    tx: &mut DbTx,
    run: Uuid,
    account: Uuid,
    rows: &[PlanRow],
) -> Result<(), DbError> {
    let first: i32 = sqlx::query_scalar(NEXT_ORDINAL)
        .bind(run)
        .fetch_one(tx.conn())
        .await?;
    insert_rows(tx, run, account, first, rows).await?;
    let (mut files, mut bytes, mut skipped) = (0_i64, 0_u64, 0_i64);
    for row in rows {
        match row {
            PlanRow::File { size, .. } => {
                files += 1;
                bytes = bytes.saturating_add(*size);
            }
            PlanRow::Skipped { .. } => skipped += 1,
        }
    }
    sqlx::query(QUEUED)
        .bind(run)
        .bind(files)
        .bind(signed(bytes))
        .bind(skipped)
        .execute(tx.conn())
        .await?;
    Ok(())
}
