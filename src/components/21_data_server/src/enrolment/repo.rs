//! The statements of enrolment and authentication on the main server. `data_servers` is installation-level and its
//! row policy admits system scope only, so each call is one short transaction in system scope; none is held across
//! the replication port, the epoch port or any other I/O. Times are bound as microseconds since the Unix epoch (SQL
//! never reads the clock).

use sc_audit::{AuditError, AuditEvent, AuditWriter};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, DbTx, RunError};
use uuid::Uuid;

const ADD: &str = "INSERT INTO data_servers (id, name, state, added_at, join_code_hash, join_code_expires_at, \
     confirmed_key_ids) VALUES ($1, $2, 'waiting_for_join', \
     'epoch'::timestamptz + $3::bigint * interval '1 microsecond', $4, \
     'epoch'::timestamptz + $5::bigint * interval '1 microsecond', '{}')";

/// A waiting data server whose join code is `$1` and has not expired at `$2`.
const FIND_CODE: &str = "SELECT id FROM data_servers WHERE join_code_hash = $1 AND state = 'waiting_for_join' \
     AND join_code_expires_at > 'epoch'::timestamptz + $2::bigint * interval '1 microsecond'";

/// Enrols the data server only if its code is still `$2`, unused and unexpired at `$5`: of two joins with one
/// code, one matches.
const ENROL: &str = "UPDATE data_servers SET state = 'enrolled', join_code_hash = NULL, \
     join_code_expires_at = NULL, token_hash = $3, public_key = $4, \
     enrolled_at = 'epoch'::timestamptz + $5::bigint * interval '1 microsecond', epoch_at_enrol = $6, \
     replication_login = $7, replication_slot = $8 \
     WHERE id = $1 AND join_code_hash = $2 AND state = 'waiting_for_join' \
     AND join_code_expires_at > 'epoch'::timestamptz + $5::bigint * interval '1 microsecond'";

const LIST: &str = "SELECT id, name, state, (extract(epoch FROM added_at) * 1000000)::bigint, \
     (extract(epoch FROM enrolled_at) * 1000000)::bigint, (extract(epoch FROM revoked_at) * 1000000)::bigint, \
     (extract(epoch FROM last_contact_at) * 1000000)::bigint, confirmed_bundle_version, confirmed_key_ids, epoch_at_enrol \
     FROM data_servers ORDER BY added_at, id";

/// Records the request only; the next authenticated contact mints the token (no raw token is stored).
const ROTATE: &str = "UPDATE data_servers \
     SET rotation_requested_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state = 'enrolled'";

/// Every credential goes, and the pending replication verifier with it (D21), so a confirmation racing the revoke
/// applies nothing. The row stays for the audit trail.
const REVOKE: &str = "UPDATE data_servers SET state = 'revoked', join_code_hash = NULL, token_hash = NULL, \
     pending_token_hash = NULL, rotation_requested_at = NULL, pending_password_verifier = NULL, \
     pending_password_version = NULL, revoked_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state <> 'revoked'";

/// The enrolled data server whose token or pending token is `$1`, locked until the authentication's statement.
const AUTH_LOOKUP: &str = "SELECT id, token_hash, pending_token_hash, rotation_requested_at IS NOT NULL, \
     epoch_at_enrol FROM data_servers \
     WHERE state = 'enrolled' AND (token_hash = $1 OR pending_token_hash = $1) FOR UPDATE";

/// Last contact moves only when it is 30 seconds old or more: a data server makes a request per file while it
/// copies, and a write per request would add a row update (and its WAL, replicated to the data servers) to each.
const CONTACT: &str = "UPDATE data_servers \
     SET last_contact_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1 \
     AND (last_contact_at IS NULL \
     OR last_contact_at <= 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' - interval '30 seconds')";

/// A new pending token replaces an unused one; the request is answered.
const MINT: &str = "UPDATE data_servers SET pending_token_hash = $3, rotation_requested_at = NULL, \
     last_contact_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1";

/// The first use of the pending token: it becomes the token and the old one stops.
const PROMOTE: &str = "UPDATE data_servers SET token_hash = pending_token_hash, pending_token_hash = NULL, \
     last_contact_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1";

/// A new data server waiting for its join, and its audit row, in one transaction.
pub(super) struct NewDataServer<'a> {
    pub id: Uuid,
    pub name: &'a str,
    pub added_at: Timestamp,
    pub join_code_hash: &'a [u8],
    pub expires_at: Timestamp,
}

pub(super) async fn add(
    db: &Db,
    audit: &AuditWriter,
    row: &NewDataServer<'_>,
    event: AuditEvent,
) -> Result<(), RunError<AuditError>> {
    db.run_system("data_server_add", async |tx| {
        sqlx::query(ADD)
            .bind(row.id)
            .bind(row.name)
            .bind(row.added_at.as_unix_micros())
            .bind(row.join_code_hash)
            .bind(row.expires_at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        audit.record_in(tx, event).await
    })
    .await
}

/// The waiting data server whose join code hashes to `code_hash`, unexpired at `now`.
pub(super) async fn find_code(
    db: &Db,
    code_hash: &[u8],
    now: Timestamp,
) -> Result<Option<Uuid>, RunError<DbError>> {
    db.run_system("data_server_join_code", async |tx| {
        sqlx::query_scalar(FIND_CODE)
            .bind(code_hash)
            .bind(now.as_unix_micros())
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// What a join stores.
pub(super) struct Enrolment<'a> {
    pub id: Uuid,
    pub code_hash: &'a [u8],
    pub token_hash: &'a [u8],
    pub public_key: &'a [u8],
    pub at: Timestamp,
    pub epoch: i64,
    pub login: &'a str,
    pub slot: &'a str,
}

/// True when the code was still unused and unexpired and the data server is now enrolled (audited in the same
/// transaction); false changes nothing.
pub(super) async fn enrol(
    db: &Db,
    audit: &AuditWriter,
    enrolment: &Enrolment<'_>,
    event: AuditEvent,
) -> Result<bool, RunError<AuditError>> {
    db.run_system("data_server_enrol", async |tx| {
        let done = sqlx::query(ENROL)
            .bind(enrolment.id)
            .bind(enrolment.code_hash)
            .bind(enrolment.token_hash)
            .bind(enrolment.public_key)
            .bind(enrolment.at.as_unix_micros())
            .bind(enrolment.epoch)
            .bind(enrolment.login)
            .bind(enrolment.slot)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        audit.record_in(tx, event).await?;
        Ok::<_, AuditError>(true)
    })
    .await
}

/// `id`, `name`, `state`, then added, enrolled, revoked and last contact in microseconds, the confirmed bundle
/// version and key ids, the database epoch of the enrolment.
pub(super) type ListedRow = (
    Uuid,
    String,
    String,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Vec<i16>,
    Option<i64>,
);

pub(super) async fn list(db: &Db) -> Result<Vec<ListedRow>, RunError<DbError>> {
    db.run_system("data_server_list", async |tx| {
        sqlx::query_as(LIST)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// True when an enrolled data server matched (rotation recorded and audited); false changes nothing.
pub(super) async fn rotate(
    db: &Db,
    audit: &AuditWriter,
    id: Uuid,
    at: Timestamp,
    event: AuditEvent,
) -> Result<bool, RunError<AuditError>> {
    changed_and_audited(db, audit, "data_server_rotate", (ROTATE, id, at), event).await
}

/// True when a waiting or enrolled data server matched (revoked and audited); false changes nothing.
pub(super) async fn revoke(
    db: &Db,
    audit: &AuditWriter,
    id: Uuid,
    at: Timestamp,
    event: AuditEvent,
) -> Result<bool, RunError<AuditError>> {
    changed_and_audited(db, audit, "data_server_revoke", (REVOKE, id, at), event).await
}

async fn changed_and_audited(
    db: &Db,
    audit: &AuditWriter,
    name: &'static str,
    (statement, id, at): (&'static str, Uuid, Timestamp),
    event: AuditEvent,
) -> Result<bool, RunError<AuditError>> {
    db.run_system(name, async |tx| {
        let done = sqlx::query(statement)
            .bind(id)
            .bind(at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        audit.record_in(tx, event).await?;
        Ok::<_, AuditError>(true)
    })
    .await
}

/// The enrolled row a presented hash matched: its stored hashes, whether a rotation was asked, its epoch.
pub(super) struct Matched {
    pub id: Uuid,
    pub token_hash: Vec<u8>,
    pub pending_token_hash: Option<Vec<u8>>,
    pub rotation_requested: bool,
    pub epoch_at_enrol: Option<i64>,
}

/// What the authentication writes once it has decided.
pub(super) enum Write {
    /// Nothing but the contact.
    Contact,
    /// A new pending token's hash.
    Mint(Vec<u8>),
    /// The pending token becomes the token.
    Promote,
}

/// Looks the presented hash up (locked), lets `decide` choose, and writes its choice and the contact in the same
/// short transaction. `decide` answers `None` to refuse (nothing is written) or the write and its result.
pub(super) async fn authenticate<T, F>(
    db: &Db,
    presented: &[u8],
    at: Timestamp,
    decide: F,
) -> Result<Option<T>, RunError<DbError>>
where
    T: Send,
    F: FnOnce(&Matched) -> Option<(Write, T)> + Send,
{
    db.run_system("data_server_authenticate", async |tx| {
        let Some(matched) = lookup(tx, presented).await? else {
            return Ok(None);
        };
        let Some((write, answer)) = decide(&matched) else {
            return Ok(None);
        };
        let (id, micros) = (matched.id, at.as_unix_micros());
        let conn = tx.conn();
        match write {
            Write::Contact => {
                sqlx::query(CONTACT)
                    .bind(id)
                    .bind(micros)
                    .execute(conn)
                    .await
            }
            Write::Mint(hash) => {
                sqlx::query(MINT)
                    .bind(id)
                    .bind(micros)
                    .bind(hash)
                    .execute(conn)
                    .await
            }
            Write::Promote => {
                sqlx::query(PROMOTE)
                    .bind(id)
                    .bind(micros)
                    .execute(conn)
                    .await
            }
        }
        .map_err(DbError::from)?;
        Ok::<_, DbError>(Some(answer))
    })
    .await
}

/// `id`, `token_hash`, `pending_token_hash`, rotation asked, `epoch_at_enrol`.
type LookupRow = (Uuid, Option<Vec<u8>>, Option<Vec<u8>>, bool, Option<i64>);

async fn lookup(tx: &mut DbTx, presented: &[u8]) -> Result<Option<Matched>, DbError> {
    let row: Option<LookupRow> = sqlx::query_as(AUTH_LOOKUP)
        .bind(presented)
        .fetch_optional(tx.conn())
        .await
        .map_err(DbError::from)?;
    Ok(
        row.and_then(|(id, token, pending, rotation_requested, epoch)| {
            token.map(|token_hash| Matched {
                id,
                token_hash,
                pending_token_hash: pending,
                rotation_requested,
                epoch_at_enrol: epoch,
            })
        }),
    )
}
