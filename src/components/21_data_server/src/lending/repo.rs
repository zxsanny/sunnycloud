//! The statements of lent computers. Each call is one short transaction in system scope (the account hook runs in the
//! scope of the transaction it is given), and every statement for a person names that person's account id. Times are
//! bound as microseconds since the Unix epoch (SQL never reads the clock).

use sc_audit::{AuditError, AuditEvent, AuditWriter};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, DbTx, RunError};
use sqlx::FromRow;
use uuid::Uuid;

use super::MAX_MACHINES_PER_PERSON;

/// Locks the person's permission row, so two adds of one person count one after the other.
const MAY_LEND_LOCKED: &str =
    "SELECT may_lend FROM storage_lending_permissions WHERE account_id = $1 FOR UPDATE";

const MAY_LEND: &str = "SELECT may_lend FROM storage_lending_permissions WHERE account_id = $1";

const COUNT_KEPT: &str =
    "SELECT count(*) FROM storage_machines WHERE account_id = $1 AND state <> 'removed'";

const ADD: &str = "INSERT INTO storage_machines (id, account_id, name, state, added_at, join_code_hash, \
     join_code_expires_at) VALUES ($1, $2, $3, 'waiting_for_join', \
     'epoch'::timestamptz + $4::bigint * interval '1 microsecond', $5, \
     'epoch'::timestamptz + $6::bigint * interval '1 microsecond')";

/// Joins the computer whose code is `$1`, unused and unexpired at `$3`, while its owner is active: of two joins with
/// one code, one matches.
const JOIN: &str = "UPDATE storage_machines m SET state = 'joined', join_code_hash = NULL, \
     join_code_expires_at = NULL, token_hash = $2, \
     joined_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond', epoch_at_join = $4 \
     WHERE join_code_hash = $1 AND state = 'waiting_for_join' \
     AND join_code_expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     AND EXISTS (SELECT 1 FROM accounts a WHERE a.id = m.account_id AND a.state = 'active') RETURNING id";

const LIST: &str = "SELECT id, account_id, name, state, (extract(epoch FROM added_at) * 1000000)::bigint AS added_at, \
     (extract(epoch FROM joined_at) * 1000000)::bigint AS joined_at, \
     (extract(epoch FROM removed_at) * 1000000)::bigint AS removed_at, \
     (extract(epoch FROM last_contact_at) * 1000000)::bigint AS last_contact_at, epoch_at_join, \
     limit_bytes, used_bytes, free_bytes, c.files, c.proven_files, c.proven_bytes, c.giving_back \
     FROM storage_machines LEFT JOIN LATERAL (SELECT count(*) AS files, count(proven_at) AS proven_files, \
     LEAST(COALESCE(sum(stored_len) FILTER (WHERE proven_at IS NOT NULL), 0), 9223372036854775807)::bigint \
     AS proven_bytes, count(*) FILTER (WHERE claimed_at IS NOT NULL AND erase_ordered_at IS NULL \
     AND (EXISTS (SELECT 1 FROM storage_returns r WHERE r.blob_id = storage_copies.blob_id) \
     OR EXISTS (SELECT 1 FROM blobs b WHERE b.id = storage_copies.blob_id AND b.unavailable_at IS NOT NULL))) AS giving_back \
     FROM storage_copies WHERE machine_id = storage_machines.id) c ON true \
     WHERE $1::uuid IS NULL OR account_id = $1 ORDER BY added_at, id";

/// A computer that never joined holds nothing: nobody has to be told to erase.
const DELETE_WAITING: &str = "DELETE FROM storage_machines WHERE id = $1 AND state = 'waiting_for_join' \
     AND ($2::uuid IS NULL OR account_id = $2)";

const REMOVE: &str = "UPDATE storage_machines SET state = 'removed', \
     removed_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state = 'joined' AND ($2::uuid IS NULL OR account_id = $2)";

const DELETE_WAITING_OF: &str =
    "DELETE FROM storage_machines WHERE account_id = $1 AND state = 'waiting_for_join'";

const REMOVE_OF: &str = "UPDATE storage_machines SET state = 'removed', \
     removed_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE account_id = $1 AND state = 'joined'";

const ALLOWED: &str =
    "SELECT account_id FROM storage_lending_permissions WHERE may_lend ORDER BY account_id";

/// Only a person lends; an unknown account and a team match nothing.
const SET_PERMISSION: &str = "INSERT INTO storage_lending_permissions (account_id, may_lend) \
     SELECT id, $2 FROM accounts WHERE id = $1 AND kind = 'person' \
     ON CONFLICT (account_id) DO UPDATE SET may_lend = EXCLUDED.may_lend";

const BY_TOKEN: &str = "SELECT m.id, m.token_hash, m.state = 'removed' AS removed, m.epoch_at_join, \
     EXISTS (SELECT 1 FROM accounts a WHERE a.id = m.account_id AND a.state = 'active') AS owner_active, \
     (m.last_contact_at IS NULL OR m.last_contact_at \
     <= 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' - interval '30 seconds') AS contact_stale \
     FROM storage_machines m WHERE m.token_hash = $1";

/// Moves only when it is 30 seconds old or more, so a computer that fetches many files does not write per request.
const CONTACT: &str = "UPDATE storage_machines \
     SET last_contact_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1 \
     AND (last_contact_at IS NULL \
     OR last_contact_at <= 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' - interval '30 seconds')";

/// The hours a computer was heard from decide whether its space counts.
const CONTACT_HOUR: &str = "INSERT INTO storage_machine_hours (machine_id, hour) \
     SELECT id, $2::bigint / 3600000000 FROM storage_machines WHERE id = $1 ON CONFLICT DO NOTHING";

pub(super) struct NewMachine<'a> {
    pub id: Uuid,
    pub account_id: Uuid,
    pub name: &'a str,
    pub added_at: Timestamp,
    pub code_hash: &'a [u8],
    pub expires_at: Timestamp,
}

pub(super) enum Added {
    Yes,
    NotAllowed,
    TooMany,
}

pub(super) async fn add(
    db: &Db,
    audit: &AuditWriter,
    row: &NewMachine<'_>,
    event: AuditEvent,
) -> Result<Added, RunError<AuditError>> {
    db.run_system("storage_machine_add", async |tx| {
        let may_lend: Option<bool> = sqlx::query_scalar(MAY_LEND_LOCKED)
            .bind(row.account_id)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        if may_lend != Some(true) {
            return Ok(Added::NotAllowed);
        }
        let kept: i64 = sqlx::query_scalar(COUNT_KEPT)
            .bind(row.account_id)
            .fetch_one(tx.conn())
            .await
            .map_err(DbError::from)?;
        if kept >= MAX_MACHINES_PER_PERSON {
            return Ok(Added::TooMany);
        }
        sqlx::query(ADD)
            .bind(row.id)
            .bind(row.account_id)
            .bind(row.name)
            .bind(row.added_at.as_unix_micros())
            .bind(row.code_hash)
            .bind(row.expires_at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        audit.record_in(tx, event).await?;
        Ok::<_, AuditError>(Added::Yes)
    })
    .await
}

pub(super) struct Join<'a> {
    pub code_hash: &'a [u8],
    pub token_hash: &'a [u8],
    pub at: Timestamp,
    pub epoch: i64,
}

/// The computer that joined, audited in the same transaction; `None` changes nothing.
pub(super) async fn join(
    db: &Db,
    audit: &AuditWriter,
    join: &Join<'_>,
    event: impl Fn(Uuid) -> AuditEvent + Send + Sync,
) -> Result<Option<Uuid>, RunError<AuditError>> {
    db.run_system("storage_machine_join", async |tx| {
        let joined: Option<Uuid> = sqlx::query_scalar(JOIN)
            .bind(join.code_hash)
            .bind(join.token_hash)
            .bind(join.at.as_unix_micros())
            .bind(join.epoch)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        if let Some(id) = joined {
            audit.record_in(tx, event(id)).await?;
        }
        Ok::<_, AuditError>(joined)
    })
    .await
}

/// Times in microseconds.
#[derive(FromRow)]
pub(super) struct ListedRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub name: String,
    pub state: String,
    pub added_at: i64,
    pub joined_at: Option<i64>,
    pub removed_at: Option<i64>,
    pub last_contact_at: Option<i64>,
    pub epoch_at_join: Option<i64>,
    pub limit_bytes: Option<i64>,
    pub used_bytes: Option<i64>,
    pub free_bytes: Option<i64>,
    pub files: i64,
    pub proven_files: i64,
    pub proven_bytes: i64,
    pub giving_back: i64,
}

/// The computers of `owner`, or all.
pub(super) async fn list(
    db: &Db,
    owner: Option<Uuid>,
) -> Result<Vec<ListedRow>, RunError<DbError>> {
    db.run_system("storage_machine_list", async |tx| {
        sqlx::query_as(LIST)
            .bind(owner)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn may_lend(db: &Db, account: Uuid) -> Result<bool, RunError<DbError>> {
    db.run_system("storage_lending_permission", async |tx| {
        let may_lend: Option<bool> = sqlx::query_scalar(MAY_LEND)
            .bind(account)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(may_lend == Some(true))
    })
    .await
}

/// True when the computer (of `owner`, when given) was waiting or joined and is now gone or removed.
pub(super) async fn remove(
    db: &Db,
    audit: &AuditWriter,
    (id, owner): (Uuid, Option<Uuid>),
    at: Timestamp,
    event: AuditEvent,
) -> Result<bool, RunError<AuditError>> {
    db.run_system("storage_machine_remove", async |tx| {
        // The delete first: a join that commits before it leaves the row for the update after it.
        let deleted = sqlx::query(DELETE_WAITING)
            .bind(id)
            .bind(owner)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?
            .rows_affected();
        let removed = sqlx::query(REMOVE)
            .bind(id)
            .bind(owner)
            .bind(at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?
            .rows_affected();
        if deleted + removed == 0 {
            return Ok(false);
        }
        audit.record_in(tx, event).await?;
        Ok::<_, AuditError>(true)
    })
    .await
}

pub(super) async fn remove_all_of(
    db: &Db,
    account: Uuid,
    at: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_machine_account_erase", async |tx| {
        sqlx::query(DELETE_WAITING_OF)
            .bind(account)
            .execute(tx.conn())
            .await?;
        sqlx::query(REMOVE_OF)
            .bind(account)
            .bind(at.as_unix_micros())
            .execute(tx.conn())
            .await?;
        Ok::<_, DbError>(())
    })
    .await
}

pub(super) async fn allowed(db: &Db) -> Result<Vec<Uuid>, RunError<DbError>> {
    db.run_system("storage_lending_allowed", async |tx| {
        sqlx::query_scalar(ALLOWED)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// False for an account that is unknown or no person.
pub(super) async fn set_permission(
    tx: &mut DbTx,
    account: Uuid,
    may_lend: bool,
) -> Result<bool, DbError> {
    let done = sqlx::query(SET_PERMISSION)
        .bind(account)
        .bind(may_lend)
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected() == 1)
}

pub(super) async fn allow(
    db: &Db,
    audit: &AuditWriter,
    (account, may_lend): (Uuid, bool),
    event: AuditEvent,
) -> Result<bool, RunError<AuditError>> {
    db.run_system("storage_lending_allow", async |tx| {
        if !set_permission(tx, account, may_lend).await? {
            return Ok(false);
        }
        audit.record_in(tx, event).await?;
        Ok::<_, AuditError>(true)
    })
    .await
}

/// The row a presented token belongs to.
#[derive(FromRow)]
pub(super) struct Known {
    pub id: Uuid,
    pub token_hash: Vec<u8>,
    pub removed: bool,
    pub epoch_at_join: i64,
    pub owner_active: bool,
    pub contact_stale: bool,
}

pub(super) async fn by_token(
    db: &Db,
    token_hash: &[u8],
    at: Timestamp,
) -> Result<Option<Known>, RunError<DbError>> {
    db.run_system("storage_machine_authenticate", async |tx| {
        sqlx::query_as(BY_TOKEN)
            .bind(token_hash)
            .bind(at.as_unix_micros())
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn contact(db: &Db, id: Uuid, at: Timestamp) -> Result<(), RunError<DbError>> {
    db.run_system("storage_machine_contact", async |tx| {
        for statement in [CONTACT, CONTACT_HOUR] {
            sqlx::query(statement)
                .bind(id)
                .bind(at.as_unix_micros())
                .execute(tx.conn())
                .await?;
        }
        Ok::<_, DbError>(())
    })
    .await
}
