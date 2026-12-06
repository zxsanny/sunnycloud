//! The removal keeper's statements on the data server's read-only replica of the main database: which held copies
//! the main server still keeps, whether the replica holds any file record at all, and the state of the accounts that
//! own held copies. They only read; `blobs` and `accounts` span every account, so each runs in system scope, in one
//! short transaction held across nothing else.

use std::collections::{HashMap, HashSet};

use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// A file the main server still keeps: committed, or kept for its retention time after it was replaced or deleted.
/// A file collected at once (`account_deleted`, `derived_removed`) or with no row is gone.
const PRESENT: &str = "SELECT b.id FROM blobs b WHERE b.id = ANY($1) AND (b.state = 'committed' \
     OR (b.state = 'gc_pending' AND EXISTS (SELECT 1 FROM blob_gc g \
     WHERE g.blob_id = b.id AND g.reason IN ('replaced', 'deleted'))))";

const ANY_RECORD: &str = "SELECT EXISTS (SELECT 1 FROM blobs)";

const ACCOUNT_STATES: &str = "SELECT id, state FROM accounts WHERE id = ANY($1)";

/// Of `ids`, the ones the main server still keeps.
pub(super) async fn present(
    replica: &Db,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, RunError<DbError>> {
    let rows: Vec<(Uuid,)> = replica
        .run_system("data_server_removal_present", async |tx| {
            sqlx::query_as(PRESENT)
                .bind(ids)
                .fetch_all(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Whether the replica holds any file record; none while the data server holds copies is no view at all (AC-5).
pub(super) async fn any_record(replica: &Db) -> Result<bool, RunError<DbError>> {
    replica
        .run_system("data_server_removal_any_record", async |tx| {
            sqlx::query_scalar(ANY_RECORD)
                .fetch_one(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await
}

/// The state of each of `accounts` that still has a row.
pub(super) async fn account_states(
    replica: &Db,
    accounts: &[Uuid],
) -> Result<HashMap<Uuid, String>, RunError<DbError>> {
    let rows: Vec<(Uuid, String)> = replica
        .run_system("data_server_removal_accounts", async |tx| {
            sqlx::query_as(ACCOUNT_STATES)
                .bind(accounts)
                .fetch_all(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(rows.into_iter().collect())
}
