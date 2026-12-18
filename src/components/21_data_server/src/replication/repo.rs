//! The statements of [`super::MainReplication`], each one short transaction in system scope (`data_servers` admits no
//! other, and the replication functions see no account). They call the SECURITY DEFINER functions of
//! `deploy/postgres/initdb.d/20-replication-admin.sql`; its two refusals come back as [`Refusal`].

use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

const CREATE: &str = "SELECT login, slot FROM sc_replication.create_login($1)";
const SET_VERIFIER: &str = "SELECT sc_replication.set_verifier($1, $2)";
const REMOVE: &str = "SELECT sc_replication.remove_login($1)";
const KEEP: &str = "SELECT id FROM data_servers WHERE state IN ('waiting_for_join', 'enrolled')";
const SWEEP: &str = "SELECT sc_replication.sweep($1)";

/// SQLSTATEs the functions raise.
const CAP_NOT_SET: &str = "SCR01";
const LOGIN_ABSENT: &str = "SCR02";

/// What a statement answered: one of the two refusals the functions raise, or any other database failure.
#[derive(Debug)]
pub(super) enum Refusal {
    CapNotSet,
    LoginAbsent,
    Db(DbError),
}

impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        let code = match &error {
            sqlx::Error::Database(database) => database.code().map(|code| code.into_owned()),
            _ => None,
        };
        match code.as_deref() {
            Some(CAP_NOT_SET) => Refusal::CapNotSet,
            Some(LOGIN_ABSENT) => Refusal::LoginAbsent,
            _ => Refusal::Db(DbError::from(error)),
        }
    }
}

/// The login and slot names of `data_server_id`, made when missing.
pub(super) async fn create(
    db: &Db,
    data_server_id: Uuid,
) -> Result<(String, String), RunError<Refusal>> {
    db.run_system("data_server_replication_create", async |tx| {
        sqlx::query_as(CREATE)
            .bind(data_server_id)
            .fetch_one(tx.conn())
            .await
            .map_err(Refusal::from)
    })
    .await
}

pub(super) async fn set_verifier(
    db: &Db,
    data_server_id: Uuid,
    verifier: &str,
) -> Result<(), RunError<Refusal>> {
    db.run_system("data_server_replication_password", async |tx| {
        sqlx::query(SET_VERIFIER)
            .bind(data_server_id)
            .bind(verifier)
            .execute(tx.conn())
            .await
            .map_err(Refusal::from)?;
        Ok(())
    })
    .await
}

/// Ends the login's connections, then drops its slot and the login; nothing to remove is not an error.
pub(super) async fn remove(db: &Db, data_server_id: Uuid) -> Result<(), RunError<Refusal>> {
    db.run_system("data_server_replication_remove", async |tx| {
        sqlx::query(REMOVE)
            .bind(data_server_id)
            .execute(tx.conn())
            .await
            .map_err(Refusal::from)?;
        Ok(())
    })
    .await
}

/// Removes the logins and slots of data servers neither enrolled nor waiting for their join; how many it removed.
/// The keep list is read in the same transaction.
pub(super) async fn sweep(db: &Db) -> Result<i32, RunError<Refusal>> {
    db.run_system("data_server_replication_sweep", async |tx| {
        let keep: Vec<Uuid> = sqlx::query_scalar(KEEP)
            .fetch_all(tx.conn())
            .await
            .map_err(Refusal::from)?;
        sqlx::query_scalar(SWEEP)
            .bind(keep)
            .fetch_one(tx.conn())
            .await
            .map_err(Refusal::from)
    })
    .await
}
