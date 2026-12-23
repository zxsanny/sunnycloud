//! The statements on team accounts (ADR-022): rows of `accounts` with `kind = 'team'`, which no identity is ever
//! bound to. `accounts` has no row-level security.

use std::sync::Arc;

use contracts::{AccountLifecycleHook, LifecycleError};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, DbTx, RunError};
use thiserror::Error;
use uuid::Uuid;

const INSERT_TEAM: &str = "INSERT INTO accounts (id, state, created_at, display_name, role, kind) \
    VALUES ($1, 'active', 'epoch'::timestamptz + $2::bigint * interval '1 microsecond', $3, 'user', 'team')";

const LIST_TEAMS: &str = "SELECT id, display_name, (extract(epoch FROM created_at) * 1000000)::bigint \
    FROM accounts WHERE kind = 'team' AND state = 'active' \
    ORDER BY lower(display_name COLLATE \"pg_c_utf8\"), id";

const GET_TEAM: &str = "SELECT id, display_name, (extract(epoch FROM created_at) * 1000000)::bigint \
    FROM accounts WHERE id = $1 AND kind = 'team' AND state = 'active'";

const RENAME_TEAM: &str =
    "UPDATE accounts SET display_name = $2 WHERE id = $1 AND kind = 'team' AND state = 'active'";

pub(crate) type TeamRow = (Uuid, String, i64);

async fn insert(tx: &mut DbTx, id: Uuid, name: &str, at: Timestamp) -> Result<(), DbError> {
    sqlx::query(INSERT_TEAM)
        .bind(id)
        .bind(at.as_unix_micros())
        .bind(name)
        .execute(tx.conn())
        .await?;
    Ok(())
}

async fn list(tx: &mut DbTx) -> Result<Vec<TeamRow>, DbError> {
    Ok(sqlx::query_as(LIST_TEAMS).fetch_all(tx.conn()).await?)
}

async fn get(tx: &mut DbTx, team: Uuid) -> Result<Option<TeamRow>, DbError> {
    Ok(sqlx::query_as(GET_TEAM)
        .bind(team)
        .fetch_optional(tx.conn())
        .await?)
}

async fn rename(tx: &mut DbTx, team: Uuid, name: &str) -> Result<bool, DbError> {
    let done = sqlx::query(RENAME_TEAM)
        .bind(team)
        .bind(name)
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected() == 1)
}

#[derive(Debug, Error)]
pub(crate) enum CreateTeamError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("lifecycle hook failed")]
    Hook(#[source] LifecycleError),
}

/// The team row and every hook's rows in one transaction. System scope, as the creation of a person's account: the
/// feed hook reads the installation epoch from the other accounts' rows.
pub(crate) async fn create(
    db: &Db,
    (id, name, at): (Uuid, &str, Timestamp),
    hooks: &[Arc<dyn AccountLifecycleHook>],
) -> Result<(), RunError<CreateTeamError>> {
    db.run_system("team_create", async |tx| {
        insert(tx, id, name, at).await?;
        for hook in hooks {
            hook.initialize(tx, id)
                .await
                .map_err(CreateTeamError::Hook)?;
        }
        Ok(())
    })
    .await
}

/// System scope: the teams of the whole installation.
pub(crate) async fn list_teams(db: &Db) -> Result<Vec<TeamRow>, RunError<DbError>> {
    db.run_system("team_list", async |tx| list(tx).await).await
}

pub(crate) async fn get_team(db: &Db, team: Uuid) -> Result<Option<TeamRow>, RunError<DbError>> {
    db.run_system("team_get", async |tx| get(tx, team).await)
        .await
}

/// `false` when `team` is no active team.
pub(crate) async fn rename_team(
    db: &Db,
    team: Uuid,
    name: &str,
) -> Result<bool, RunError<DbError>> {
    db.run_system("team_rename", async |tx| rename(tx, team, name).await)
        .await
}
