//! The statements of `server_space_limits`. The table is installation-level, so they run in system scope, each a short
//! transaction.

use contracts::SpaceLimit;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

const ALL: &str = "SELECT data_server_id, limit_bytes FROM server_space_limits";

/// Nothing is written for a data server that is not there or was revoked.
const SET: &str = "INSERT INTO server_space_limits (data_server_id, limit_bytes) SELECT $1::uuid, $2::bigint \
     WHERE $1 IS NULL OR EXISTS (SELECT 1 FROM data_servers WHERE id = $1 AND state <> 'revoked') \
     ON CONFLICT (data_server_id) DO UPDATE SET limit_bytes = EXCLUDED.limit_bytes";

const REMOVE: &str = "DELETE FROM server_space_limits WHERE data_server_id IS NOT DISTINCT FROM $1";

pub(super) async fn all(db: &Db) -> Result<Vec<SpaceLimit>, RunError<DbError>> {
    let rows: Vec<(Option<Uuid>, i64)> = db
        .run_system("server_space_limits", async |tx| {
            sqlx::query_as(ALL)
                .fetch_all(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(rows
        .into_iter()
        .map(|(data_server, limit_bytes)| SpaceLimit {
            data_server,
            limit_bytes,
        })
        .collect())
}

/// `false` when there is no such data server.
pub(super) async fn set(
    db: &Db,
    data_server: Option<Uuid>,
    limit: Option<i64>,
) -> Result<bool, RunError<DbError>> {
    db.run_system("server_space_limit_set", async |tx| {
        let Some(bytes) = limit else {
            sqlx::query(REMOVE)
                .bind(data_server)
                .execute(tx.conn())
                .await?;
            return Ok(true);
        };
        let written = sqlx::query(SET)
            .bind(data_server)
            .bind(bytes)
            .execute(tx.conn())
            .await?;
        Ok::<_, DbError>(written.rows_affected() > 0)
    })
    .await
}
