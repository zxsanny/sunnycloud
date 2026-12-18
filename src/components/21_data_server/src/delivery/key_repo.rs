//! The statements of key delivery on the main server. `data_servers` and `data_server_key_overrides` are
//! installation-level and their row policies admit system scope only, so each call is one short transaction in
//! system scope; none is held across sealing, the replication login (`ReplicationAccess::set_verifier`) or any other
//! I/O.

use contracts::{ReplicationLogin, ScramVerifier};
use sc_audit::{AuditError, AuditEvent, AuditWriter};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// Raises the version of an enrolled data server's bundle by one and reads its public key in the same statement.
/// A row that has never had a bundle starts at 1.
const NEXT_BUNDLE: &str = "UPDATE data_servers SET bundle_version = COALESCE(bundle_version, 0) + 1 \
     WHERE id = $1 AND state = 'enrolled' \
     RETURNING bundle_version, public_key, replication_login, replication_slot";

/// Keeps the verifier of bundle `$2`'s replication password as pending (D21), with the digests of the database
/// certificates sealed into it (`$4`, D25), replacing an older pending one. A revoked row, a newer pending version or
/// a newer live version matches no row.
const STAGE_PASSWORD: &str = "UPDATE data_servers SET pending_password_verifier = $3, \
     pending_password_version = $2, pending_db_cert_digests = $4 \
     WHERE id = $1 AND state = 'enrolled' \
     AND (pending_password_version IS NULL OR pending_password_version < $2) \
     AND (live_password_version IS NULL OR live_password_version < $2)";

/// What `confirm` decides from: the last sealed version, the pending verifier with its version, the live version.
const CONFIRM_READ: &str = "SELECT bundle_version, pending_password_version, pending_password_verifier, \
     live_password_version FROM data_servers WHERE id = $1 AND state = 'enrolled'";

/// Records what an enrolled data server holds and the version it confirmed, unless a newer version is already
/// confirmed (then only the contact); when `$5` (the pending verifier of version `$2` was applied) also the live
/// version, never lowering it, and clears the pending verifier only if it is still version `$2`'s (a newer seal's
/// stays), moving that version's certificate digests to the confirmed ones. A version newer than the last one sealed
/// matches no row. Every SET expression reads the row as it was, so the pending columns clear together and the ids
/// and digests follow the version they belong to.
const CONFIRM: &str = "UPDATE data_servers SET \
     confirmed_key_ids = CASE WHEN confirmed_bundle_version IS NULL OR confirmed_bundle_version <= $2 THEN $3 \
     ELSE confirmed_key_ids END, \
     confirmed_bundle_version = GREATEST(confirmed_bundle_version, $2), \
     last_contact_at = 'epoch'::timestamptz + $4::bigint * interval '1 microsecond', \
     confirmed_db_cert_digests = CASE WHEN $5 AND pending_password_version = $2 \
     THEN COALESCE(pending_db_cert_digests, '{}') ELSE confirmed_db_cert_digests END, \
     live_password_version = CASE WHEN $5 AND (live_password_version IS NULL OR live_password_version < $2) \
     THEN $2 ELSE live_password_version END, \
     pending_password_verifier = CASE WHEN $5 AND pending_password_version = $2 THEN NULL \
     ELSE pending_password_verifier END, \
     pending_password_version = CASE WHEN $5 AND pending_password_version = $2 THEN NULL \
     ELSE pending_password_version END, \
     pending_db_cert_digests = CASE WHEN $5 AND pending_password_version = $2 THEN NULL \
     ELSE pending_db_cert_digests END \
     WHERE id = $1 AND state = 'enrolled' AND bundle_version IS NOT NULL AND $2 <= bundle_version";

/// Enrolled data servers that confirmed keys at least once and lack key `$1`. Waiting and revoked rows never count;
/// a row that never confirmed gets the whole ring with its first bundle; a row enrolled before the database epoch
/// `$2` (a restore) is refused at authentication, so it can never confirm again and does not count either.
const MISSING: &str = "SELECT id FROM data_servers \
     WHERE state = 'enrolled' AND cardinality(confirmed_key_ids) > 0 \
     AND epoch_at_enrol IS NOT NULL AND epoch_at_enrol >= $2 \
     AND NOT ($1 = ANY (confirmed_key_ids)) ORDER BY id";

/// Enrolled data servers, counted as in `MISSING`, whose confirmed bundle lacks the certificate of digest `$1`.
const LACKING_CERTIFICATE: &str = "SELECT id FROM data_servers \
     WHERE state = 'enrolled' AND cardinality(confirmed_key_ids) > 0 \
     AND epoch_at_enrol IS NOT NULL AND epoch_at_enrol >= $2 \
     AND NOT ($1 = ANY (confirmed_db_cert_digests)) ORDER BY id";

const OVERRIDDEN: &str =
    "SELECT EXISTS (SELECT 1 FROM data_server_key_overrides WHERE master_key_id = $1)";

/// The first override of a key id is kept; a repeated one changes nothing.
const OVERRIDE: &str = "INSERT INTO data_server_key_overrides (master_key_id, overridden_at, overridden_by) \
     VALUES ($1, 'epoch'::timestamptz + $2::bigint * interval '1 microsecond', $3) \
     ON CONFLICT (master_key_id) DO NOTHING";

/// A raised bundle version with what the bundle is sealed to and names.
pub(super) struct NextBundle {
    pub version: i64,
    pub public_key: Vec<u8>,
    /// `None` for a row enrolled without them, which no enrolment writes.
    pub login: Option<ReplicationLogin>,
}

/// `bundle_version`, `public_key`, `replication_login`, `replication_slot`.
type NextBundleRow = (i64, Option<Vec<u8>>, Option<String>, Option<String>);

/// The new bundle version, the stored public key and the replication login's names; `None` for an unknown, waiting
/// or revoked data server.
pub(super) async fn next_bundle(
    db: &Db,
    data_server_id: Uuid,
) -> Result<Option<NextBundle>, RunError<DbError>> {
    db.run_system("data_server_bundle_version", async |tx| {
        let row: Option<NextBundleRow> = sqlx::query_as(NEXT_BUNDLE)
            .bind(data_server_id)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(row.and_then(|(version, key, login_name, slot_name)| {
            Some(NextBundle {
                version,
                public_key: key?,
                login: login_name
                    .zip(slot_name)
                    .map(|(login_name, slot_name)| ReplicationLogin {
                        login_name,
                        slot_name,
                    }),
            })
        }))
    })
    .await
}

/// True when the verifier was stored as pending for `version`; false for a revoked row or when a newer version is
/// already pending or live.
pub(super) async fn stage_password(
    db: &Db,
    data_server_id: Uuid,
    version: i64,
    verifier: &ScramVerifier,
    cert_digests: &[Vec<u8>],
) -> Result<bool, RunError<DbError>> {
    db.run_system("data_server_password_staged", async |tx| {
        let done = sqlx::query(STAGE_PASSWORD)
            .bind(data_server_id)
            .bind(version)
            .bind(verifier.0.as_str())
            .bind(cert_digests)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(done.rows_affected() == 1)
    })
    .await
}

/// The password state of an enrolled data server, read before a confirmation.
pub(super) struct PasswordState {
    pub bundle_version: Option<i64>,
    pub pending: Option<(i64, ScramVerifier)>,
    pub live_version: Option<i64>,
}

/// `bundle_version`, `pending_password_version`, `pending_password_verifier`, `live_password_version`.
type PasswordRow = (Option<i64>, Option<i64>, Option<String>, Option<i64>);

/// `None` for an unknown, waiting or revoked data server.
pub(super) async fn password_state(
    db: &Db,
    data_server_id: Uuid,
) -> Result<Option<PasswordState>, RunError<DbError>> {
    db.run_system("data_server_password_read", async |tx| {
        let row: Option<PasswordRow> = sqlx::query_as(CONFIRM_READ)
            .bind(data_server_id)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(row.map(
            |(bundle_version, pending_version, verifier, live_version)| PasswordState {
                bundle_version,
                pending: pending_version.zip(verifier.map(ScramVerifier)),
                live_version,
            },
        ))
    })
    .await
}

/// What one confirmation records.
pub(super) struct Confirmation<'a> {
    pub version: i64,
    pub key_ids: &'a [i16],
    pub at: Timestamp,
    /// The pending verifier of `version` was applied to the login.
    pub applied: bool,
}

/// True when the row matched: an enrolled data server and a version not newer than its last bundle.
pub(super) async fn confirm(
    db: &Db,
    data_server_id: Uuid,
    confirmation: &Confirmation<'_>,
) -> Result<bool, RunError<DbError>> {
    db.run_system("data_server_keys_confirmed", async |tx| {
        let done = sqlx::query(CONFIRM)
            .bind(data_server_id)
            .bind(confirmation.version)
            .bind(confirmation.key_ids)
            .bind(confirmation.at.as_unix_micros())
            .bind(confirmation.applied)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(done.rows_affected() == 1)
    })
    .await
}

/// The data servers enrolled under `db_epoch` or later whose confirmed bundle lacks the certificate of `digest`.
pub(super) async fn lacking_certificate(
    db: &Db,
    digest: &[u8],
    db_epoch: i64,
) -> Result<Vec<Uuid>, RunError<DbError>> {
    db.run_system("data_server_certificate_gate", async |tx| {
        sqlx::query_scalar(LACKING_CERTIFICATE)
            .bind(digest)
            .bind(db_epoch)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// The data servers enrolled under `db_epoch` or later lacking `key_id`, and whether the gate was overridden for it,
/// read in one transaction.
pub(super) async fn gate(
    db: &Db,
    key_id: i16,
    db_epoch: i64,
) -> Result<(Vec<Uuid>, bool), RunError<DbError>> {
    db.run_system("data_server_key_gate", async |tx| {
        let missing = missing(tx, key_id, db_epoch).await?;
        let overridden = overridden(tx, key_id).await?;
        Ok::<_, DbError>((missing, overridden))
    })
    .await
}

/// Stores the override (kept when it exists), writes the audit row and reads the gate, in one transaction: a
/// failed audit row rolls the override back.
pub(super) async fn override_gate(
    db: &Db,
    audit: &AuditWriter,
    (key_id, db_epoch): (i16, i64),
    by: Option<Uuid>,
    at: Timestamp,
    event: AuditEvent,
) -> Result<Vec<Uuid>, RunError<AuditError>> {
    db.run_system("data_server_key_gate_override", async |tx| {
        sqlx::query(OVERRIDE)
            .bind(key_id)
            .bind(at.as_unix_micros())
            .bind(by)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        let missing = missing(tx, key_id, db_epoch).await?;
        audit.record_in(tx, event).await?;
        Ok::<_, AuditError>(missing)
    })
    .await
}

async fn missing(tx: &mut sc_db::DbTx, key_id: i16, db_epoch: i64) -> Result<Vec<Uuid>, DbError> {
    let rows: Vec<(Uuid,)> = sqlx::query_as(MISSING)
        .bind(key_id)
        .bind(db_epoch)
        .fetch_all(tx.conn())
        .await
        .map_err(DbError::from)?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

async fn overridden(tx: &mut sc_db::DbTx, key_id: i16) -> Result<bool, DbError> {
    sqlx::query_scalar(OVERRIDDEN)
        .bind(key_id)
        .fetch_one(tx.conn())
        .await
        .map_err(DbError::from)
}
