//! The statements of the admin views, the limit and the lifecycle hook. Account-scoped statements run on the
//! caller's transaction.

use sc_db::{Db, DbError, DbTx, RunError};
use uuid::Uuid;

const VIEW: &str =
    "SELECT limit_bytes, used_bytes, reserved_bytes FROM quota WHERE account_id = $1";

const VIEWS: &str = "SELECT account_id, limit_bytes, used_bytes, reserved_bytes \
     FROM quota WHERE account_id = ANY($1)";

const SET_LIMIT: &str = "UPDATE quota SET limit_bytes = $2 WHERE account_id = $1";

const INSERT: &str = "INSERT INTO quota (account_id) VALUES ($1)";

const LOCK_COUNTERS: &str =
    "SELECT used_bytes, reserved_bytes FROM quota WHERE account_id = $1 FOR UPDATE";

const REPAIR: &str = "UPDATE quota SET used_bytes = $2, reserved_bytes = $3 WHERE account_id = $1";

const DELETE: &str = "DELETE FROM quota WHERE account_id = $1";

/// One row of `quota`, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub limit: Option<i64>,
    pub used: i64,
    pub reserved: i64,
}

pub async fn view(tx: &mut DbTx, account: Uuid) -> Result<Option<Row>, DbError> {
    let row: Option<(Option<i64>, i64, i64)> = sqlx::query_as(VIEW)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?;
    Ok(row.map(|(limit, used, reserved)| Row {
        limit,
        used,
        reserved,
    }))
}

/// One statement for all ids. A row-level policy shows an account scope only its own row, so this is the one
/// read of the crate that runs in system scope; the caller names the ids.
pub async fn views(db: &Db, accounts: &[Uuid]) -> Result<Vec<(Uuid, Row)>, RunError<DbError>> {
    db.run_system("quota_views", async |tx| {
        let rows: Vec<(Uuid, Option<i64>, i64, i64)> = sqlx::query_as(VIEWS)
            .bind(accounts)
            .fetch_all(tx.conn())
            .await?;
        Ok::<_, DbError>(
            rows.into_iter()
                .map(|(account, limit, used, reserved)| {
                    (
                        account,
                        Row {
                            limit,
                            used,
                            reserved,
                        },
                    )
                })
                .collect(),
        )
    })
    .await
}

/// Whether the account has a row.
pub async fn set_limit(tx: &mut DbTx, account: Uuid, limit: Option<i64>) -> Result<bool, DbError> {
    let done = sqlx::query(SET_LIMIT)
        .bind(account)
        .bind(limit)
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected() == 1)
}

/// Stored `(used_bytes, reserved_bytes)` before the call, or `None` when the account has no row. Runs in system
/// scope because the operator names the account; with `repair` the supplied values replace the stored ones in
/// the same transaction, under the row lock taken by the read.
pub async fn recompute(
    db: &Db,
    account: Uuid,
    live_bytes: i64,
    reserved_bytes: i64,
    repair: bool,
) -> Result<Option<(i64, i64)>, RunError<DbError>> {
    db.run_system("quota_recompute", async |tx| {
        let stored: Option<(i64, i64)> = sqlx::query_as(LOCK_COUNTERS)
            .bind(account)
            .fetch_optional(tx.conn())
            .await?;
        if let Some((used, reserved)) = stored
            && repair
            && (used, reserved) != (live_bytes, reserved_bytes)
        {
            sqlx::query(REPAIR)
                .bind(account)
                .bind(live_bytes)
                .bind(reserved_bytes)
                .execute(tx.conn())
                .await?;
        }
        Ok::<_, DbError>(stored)
    })
    .await
}

pub async fn insert(tx: &mut DbTx, account: Uuid) -> Result<(), DbError> {
    sqlx::query(INSERT).bind(account).execute(tx.conn()).await?;
    Ok(())
}

pub async fn delete(tx: &mut DbTx, account: Uuid) -> Result<(), DbError> {
    sqlx::query(DELETE).bind(account).execute(tx.conn()).await?;
    Ok(())
}
