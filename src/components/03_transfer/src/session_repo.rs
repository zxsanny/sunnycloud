//! The `upload_sessions` statements of `start_upload`, the `put_block` checkpoint, the lazy load,
//! `abort_upload`, `stage_small`, the commit effects, the staged rows of `commit_batch`, the reaper, the account
//! erase and `ReservationSource`. Every statement names the account, so a row of another account is never read or
//! written even in system scope; those that find or count rows for a caller also name who sends
//! (`created_by`: a member of a share or an upload link, NULL for the account itself). Timestamps travel as Unix microseconds.

use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sc_ids::Hash32;
use sqlx::Row;
use uuid::Uuid;

use crate::access::Sender;
use crate::piece_repo;
use crate::progress::Unsaved;

/// The unique key that makes a start idempotent by account, sender and `client_key`.
pub(crate) const CLIENT_KEY_INDEX: &str = "upload_sessions_sender_client_key_key";

const BY_KEY: &str = "SELECT id, declared_size, block_count, received, \
     (extract(epoch FROM expires_at) * 1000000)::bigint, committed_revision_id \
     FROM upload_sessions WHERE account_id = $1 AND client_key = $2 AND created_by IS NOT DISTINCT FROM $3";

// The one "delete sessions" claim of the reaper and the account erase: rows of the account (open, staged or
// committed), past `expires_at` when `$2` is set (the reaper; the erase takes every row), of one key of the sender
// `$5` when `$3` is set, at most `$4`. The lock waits for a running checkpoint or commit and re-checks the expiry it
// rolled. A committed row holds no reservation and its blob is the revision's; an open row returns what its deleter settles.
// The claim is a materialised CTE: as an `IN (... LIMIT)` subquery a rescan may pick another set of rows with the
// same `expires_at` and delete more than `$4` (seen with 231 rows of one expiry and `$4 = 100`).
const DELETE_ROWS: &str = "WITH picked AS MATERIALIZED ( \
     SELECT id FROM upload_sessions WHERE account_id = $1 \
     AND ($2::bigint IS NULL OR expires_at <= 'epoch'::timestamptz + $2::bigint * interval '1 microsecond') \
     AND ($3::text IS NULL OR (client_key = $3 AND created_by IS NOT DISTINCT FROM $5)) \
     ORDER BY expires_at LIMIT $4 FOR UPDATE) \
     DELETE FROM upload_sessions s USING picked WHERE s.account_id = $1 AND s.id = picked.id \
     RETURNING s.id, s.blob_id, s.reserved_bytes, s.committed_revision_id IS NULL, \
     (s.block_count > 1 OR s.received = '\\x00'::bytea)";

// Every row of the account counts, expired ones too: their reservation stays in 07a until the reaper releases it.
const OPEN_RESERVED: &str = "SELECT coalesce(sum(reserved_bytes), 0)::bigint FROM upload_sessions \
     WHERE account_id = $1";

// Open large-path sessions: not committed, and either more than one block (a staged row has 0 or 1) or one
// block not yet received (a staged row is inserted with its block received). A one-block large session whose
// block has arrived is indistinguishable from a staged row until a column tells them apart.
const COUNT_OPEN_LARGE: &str = "SELECT count(*) FROM upload_sessions \
     WHERE account_id = $1 AND created_by IS NOT DISTINCT FROM $2 AND committed_revision_id IS NULL \
     AND (block_count > 1 OR received = '\\x00'::bytea)";

// Staged rows: open, at most one block and every block received (the complement of COUNT_OPEN_LARGE among open
// rows; see there for the one-block large session counted here until it commits).
const COUNT_STAGED: &str = "SELECT count(*) FROM upload_sessions \
     WHERE account_id = $1 AND created_by IS NOT DISTINCT FROM $2 AND committed_revision_id IS NULL \
     AND block_count <= 1 AND received <> '\\x00'::bytea";

// What a repeated `stage_small` compares: the first block hash only (a staged row has at most one), so a large
// session's hash array is never read in full.
const STAGED_BY_KEY: &str = "SELECT declared_size, block_count, received, \
     substring(block_hashes FROM 1 FOR 32), committed_revision_id IS NOT NULL, \
     (extract(epoch FROM expires_at) * 1000000)::bigint \
     FROM upload_sessions WHERE account_id = $1 AND client_key = $2 AND created_by IS NOT DISTINCT FROM $3";

const INSERT: &str = "INSERT INTO upload_sessions (id, account_id, blob_id, client_key, declared_size, \
     block_count, reserved_bytes, received, block_hashes, created_at, last_checkpoint_at, expires_at, created_by) \
     VALUES ($1, $2, $3, $4, $5, $6, $5, $7, $8, \
     'epoch'::timestamptz + $9::bigint * interval '1 microsecond', \
     'epoch'::timestamptz + $9::bigint * interval '1 microsecond', \
     'epoch'::timestamptz + $10::bigint * interval '1 microsecond', $11)";

const DELETE_OPEN: &str = "DELETE FROM upload_sessions \
     WHERE id = $1 AND account_id = $2 AND committed_revision_id IS NULL";

// A checkpoint rewrites the progress columns (empty for a session of more than one block, whose changed pieces
// follow in `upload_session_pieces`) and rolls the expiry; a committed or already expired row is never
// written (the reaper owns an expired one). `$7` is the expiry its writer knows: an earlier one in the row was set by a
// revoke of the upload link, and stays.
const CHECKPOINT: &str = "UPDATE upload_sessions SET received = $3, block_hashes = $4, \
     last_checkpoint_at = 'epoch'::timestamptz + $5::bigint * interval '1 microsecond', \
     expires_at = 'epoch'::timestamptz + $6::bigint * interval '1 microsecond' \
     WHERE id = $1 AND account_id = $2 AND committed_revision_id IS NULL \
     AND expires_at > 'epoch'::timestamptz + $5::bigint * interval '1 microsecond' \
     AND expires_at >= 'epoch'::timestamptz + $7::bigint * interval '1 microsecond'";

// An open session that has not expired: what the progress entry is rebuilt from after a restart.
const OPEN_SESSION: &str = "SELECT blob_id, declared_size, block_count, received, block_hashes, \
     (extract(epoch FROM expires_at) * 1000000)::bigint \
     FROM upload_sessions WHERE id = $1 AND account_id = $2 AND committed_revision_id IS NULL \
     AND expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     AND created_by IS NOT DISTINCT FROM $4";

// Abort: an open, unexpired row only (an expired one is the reaper's); the deleter settles the reservation.
const DELETE_OPEN_RETURNING: &str = "DELETE FROM upload_sessions \
     WHERE id = $1 AND account_id = $2 AND committed_revision_id IS NULL \
     AND expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     AND created_by IS NOT DISTINCT FROM $4 RETURNING blob_id, reserved_bytes";

// `commit_batch`: the open, unexpired staged rows (see COUNT_STAGED) a batch names by key.
const STAGED_BY_KEYS: &str = "SELECT id, client_key, blob_id, declared_size, reserved_bytes, \
     substring(block_hashes FROM 1 FOR 32) \
     FROM upload_sessions WHERE account_id = $1 AND client_key = ANY($2) \
     AND created_by IS NOT DISTINCT FROM $4 \
     AND committed_revision_id IS NULL AND block_count <= 1 AND received <> '\\x00'::bytea \
     AND expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond'";

// The commit effect's lock: an open row only, so an aborted, reaped or already committed session gives no row.
const LOCK_OPEN: &str = "SELECT 1 FROM upload_sessions \
     WHERE id = $1 AND account_id = $2 AND committed_revision_id IS NULL FOR UPDATE";

// A large session's row becomes the committed-key record (owner decision 2026-11-13): no reservation, kept until
// commit time + `upload_session_ttl`.
const MARK_COMMITTED: &str = "UPDATE upload_sessions SET committed_revision_id = $3, reserved_bytes = 0, \
     expires_at = 'epoch'::timestamptz + $4::bigint * interval '1 microsecond' \
     WHERE id = $1 AND account_id = $2 AND committed_revision_id IS NULL";

/// The row a `client_key` names. `committed_revision_id` is `Some` once its commit created that revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyRow {
    pub id: Uuid,
    pub declared_size: i64,
    pub block_count: i32,
    /// Every block's bit while the session is open; the row's own column once it is committed.
    pub received: Vec<u8>,
    pub expires_at: Timestamp,
    pub committed_revision_id: Option<Uuid>,
}

/// A new session row; `reserved_bytes` equals `declared_size`. [`insert`] writes it with nothing received,
/// [`insert_staged`] with its only block (if any) received.
pub(crate) struct NewSession<'a> {
    pub id: Uuid,
    pub sender: Sender,
    pub blob_id: Uuid,
    pub client_key: &'a str,
    pub declared_size: i64,
    pub block_count: i32,
    pub now: Timestamp,
    pub expires_at: Timestamp,
}

pub(crate) async fn by_key(
    tx: &mut DbTx,
    sender: Sender,
    client_key: &str,
) -> Result<Option<KeyRow>, DbError> {
    let row = sqlx::query(BY_KEY)
        .bind(sender.account)
        .bind(client_key)
        .bind(sender.member)
        .fetch_optional(tx.conn())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let (id, block_count) = (row.try_get(0)?, row.try_get(2)?);
    let committed_revision_id: Option<Uuid> = row.try_get(5)?;
    let received = if block_count > 1 && committed_revision_id.is_none() {
        piece_repo::received(tx, sender.account, id, block_count).await?
    } else {
        row.try_get(3)?
    };
    Ok(Some(KeyRow {
        id,
        declared_size: row.try_get(1)?,
        block_count,
        received,
        expires_at: Timestamp::from_unix_micros(row.try_get(4)?),
        committed_revision_id,
    }))
}

/// The one expiry rule of a session or staged row: gone once `now` reaches `expires_at` (`last_checkpoint_at +
/// upload_session_ttl`). The statements apply the same comparison with the caller's `now`.
pub(crate) fn is_expired(expires_at: Timestamp, now: Timestamp) -> bool {
    now >= expires_at
}

/// A row the reaper or the account erase deleted. `open` rows held `reserved_bytes` and their `uploading` blob row;
/// `large` tells a large-path session from a staged row as the session cap does (a one-block session with its
/// block counts as staged).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeletedRow {
    pub id: Uuid,
    pub blob_id: Uuid,
    pub reserved_bytes: i64,
    pub open: bool,
    pub large: bool,
}

/// Deletes up to `limit` rows of `account` (of one `key` of one sender alone when given), only those expired at
/// `expired_at` when it is given.
pub(crate) async fn delete_rows(
    tx: &mut DbTx,
    account: Uuid,
    key: Option<(Sender, &str)>,
    expired_at: Option<Timestamp>,
    limit: i64,
) -> Result<Vec<DeletedRow>, DbError> {
    let rows: Vec<(Uuid, Uuid, i64, bool, bool)> = sqlx::query_as(DELETE_ROWS)
        .bind(account)
        .bind(expired_at.map(Timestamp::as_unix_micros))
        .bind(key.map(|(_, client_key)| client_key))
        .bind(limit)
        .bind(key.and_then(|(sender, _)| sender.member))
        .fetch_all(tx.conn())
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, blob_id, reserved_bytes, open, large)| DeletedRow {
            id,
            blob_id,
            reserved_bytes,
            open,
            large,
        })
        .collect())
}

/// The bytes the account's session and staged rows hold reserved.
pub(crate) async fn open_reserved(tx: &mut DbTx, account: Uuid) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar(OPEN_RESERVED)
        .bind(account)
        .fetch_one(tx.conn())
        .await?)
}

pub(crate) async fn count_staged(tx: &mut DbTx, sender: Sender) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar(COUNT_STAGED)
        .bind(sender.account)
        .bind(sender.member)
        .fetch_one(tx.conn())
        .await?)
}

/// The row a `staged_key` names as a repeated `stage_small` compares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StagedKeyRow {
    pub declared_size: i64,
    pub block_count: i32,
    pub received: Vec<u8>,
    /// The first 32 bytes of `block_hashes`; empty for a row without blocks.
    pub first_hash: Vec<u8>,
    pub committed: bool,
    pub expires_at: Timestamp,
}

pub(crate) async fn staged_by_key(
    tx: &mut DbTx,
    sender: Sender,
    client_key: &str,
) -> Result<Option<StagedKeyRow>, DbError> {
    let row = sqlx::query(STAGED_BY_KEY)
        .bind(sender.account)
        .bind(client_key)
        .bind(sender.member)
        .fetch_optional(tx.conn())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(StagedKeyRow {
        declared_size: row.try_get(0)?,
        block_count: row.try_get(1)?,
        received: row.try_get(2)?,
        first_hash: row.try_get(3)?,
        committed: row.try_get(4)?,
        expires_at: Timestamp::from_unix_micros(row.try_get(5)?),
    }))
}

/// A staged row as `commit_batch` publishes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StagedRow {
    pub id: Uuid,
    pub client_key: String,
    pub blob_id: Uuid,
    pub declared_size: i64,
    pub reserved_bytes: i64,
    /// The hash of its only block; empty for a zero-byte file.
    pub first_hash: Vec<u8>,
}

/// The open staged rows of the sender among `keys` that have not expired at `now`.
pub(crate) async fn staged_by_keys(
    tx: &mut DbTx,
    sender: Sender,
    keys: &[String],
    now: Timestamp,
) -> Result<Vec<StagedRow>, DbError> {
    let rows = sqlx::query(STAGED_BY_KEYS)
        .bind(sender.account)
        .bind(keys)
        .bind(now.as_unix_micros())
        .bind(sender.member)
        .fetch_all(tx.conn())
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(StagedRow {
                id: row.try_get(0)?,
                client_key: row.try_get(1)?,
                blob_id: row.try_get(2)?,
                declared_size: row.try_get(3)?,
                reserved_bytes: row.try_get(4)?,
                first_hash: row.try_get(5)?,
            })
        })
        .collect()
}

pub(crate) async fn count_open_large(tx: &mut DbTx, sender: Sender) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar(COUNT_OPEN_LARGE)
        .bind(sender.account)
        .bind(sender.member)
        .fetch_one(tx.conn())
        .await?)
}

pub(crate) async fn insert(tx: &mut DbTx, session: &NewSession<'_>) -> Result<(), DbError> {
    match session.block_count {
        1 => insert_row(tx, session, &[0], &[0; 32]).await,
        _ => insert_row(tx, session, &[], &[]).await,
    }
}

/// A staged row: `hash` is the hash of its only block, `None` for a zero-byte file (no block).
pub(crate) async fn insert_staged(
    tx: &mut DbTx,
    session: &NewSession<'_>,
    hash: Option<&Hash32>,
) -> Result<(), DbError> {
    match hash {
        Some(hash) => insert_row(tx, session, &[1], hash.as_bytes()).await,
        None => insert_row(tx, session, &[], &[]).await,
    }
}

async fn insert_row(
    tx: &mut DbTx,
    session: &NewSession<'_>,
    received: &[u8],
    block_hashes: &[u8],
) -> Result<(), DbError> {
    sqlx::query(INSERT)
        .bind(session.id)
        .bind(session.sender.account)
        .bind(session.blob_id)
        .bind(session.client_key)
        .bind(session.declared_size)
        .bind(session.block_count)
        .bind(received)
        .bind(block_hashes)
        .bind(session.now.as_unix_micros())
        .bind(session.expires_at.as_unix_micros())
        .bind(session.sender.member)
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Deletes an open session row; returns the rows removed, 0 or 1.
pub(crate) async fn delete_open(tx: &mut DbTx, account: Uuid, id: Uuid) -> Result<u64, DbError> {
    let done = sqlx::query(DELETE_OPEN)
        .bind(id)
        .bind(account)
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected())
}

/// The progress of an open session as a checkpoint writes it.
pub(crate) struct Progress<'a> {
    pub id: Uuid,
    pub account: Uuid,
    pub unsaved: &'a Unsaved,
    pub now: Timestamp,
    pub expires_at: Timestamp,
    /// The expiry of the last checkpoint, the start or the load.
    pub known_expiry: Timestamp,
}

/// Writes a checkpoint; returns the rows written, 0 when the session is gone, committed, expired or ended early.
pub(crate) async fn checkpoint(tx: &mut DbTx, progress: &Progress<'_>) -> Result<u64, DbError> {
    let done = sqlx::query(CHECKPOINT)
        .bind(progress.id)
        .bind(progress.account)
        .bind(&progress.unsaved.received)
        .bind(&progress.unsaved.block_hashes)
        .bind(progress.now.as_unix_micros())
        .bind(progress.expires_at.as_unix_micros())
        .bind(progress.known_expiry.as_unix_micros())
        .execute(tx.conn())
        .await?;
    // The update holds the row lock, so the pieces of one session are written by one checkpoint at a time.
    if done.rows_affected() > 0 && !progress.unsaved.pieces.is_empty() {
        let pieces = &progress.unsaved.pieces;
        piece_repo::save(tx, progress.account, progress.id, pieces).await?;
    }
    Ok(done.rows_affected())
}

/// An open session as the lazy load reads it: `received` and `block_hashes` cover every block, whether they came
/// from the row or from its pieces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenRow {
    pub blob_id: Uuid,
    pub declared_size: i64,
    pub block_count: i32,
    pub received: Vec<u8>,
    pub block_hashes: Vec<u8>,
    pub expires_at: Timestamp,
}

/// The open, unexpired session `id` of the sender; `None` when absent, of someone else, committed or expired at
/// `now`.
pub(crate) async fn open_session(
    tx: &mut DbTx,
    sender: Sender,
    id: Uuid,
    now: Timestamp,
) -> Result<Option<OpenRow>, DbError> {
    let row = sqlx::query(OPEN_SESSION)
        .bind(id)
        .bind(sender.account)
        .bind(now.as_unix_micros())
        .bind(sender.member)
        .fetch_optional(tx.conn())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let block_count = row.try_get(2)?;
    let (received, block_hashes) = if block_count > 1 {
        piece_repo::whole(tx, sender.account, id, block_count).await?
    } else {
        (row.try_get(3)?, row.try_get(4)?)
    };
    Ok(Some(OpenRow {
        blob_id: row.try_get(0)?,
        declared_size: row.try_get(1)?,
        block_count,
        received,
        block_hashes,
        expires_at: Timestamp::from_unix_micros(row.try_get(5)?),
    }))
}

/// Deletes the open, unexpired session `id` of the sender; returns its `(blob_id, reserved_bytes)`, `None` when no
/// row went.
pub(crate) async fn delete_open_returning(
    tx: &mut DbTx,
    sender: Sender,
    id: Uuid,
    now: Timestamp,
) -> Result<Option<(Uuid, i64)>, DbError> {
    Ok(sqlx::query_as(DELETE_OPEN_RETURNING)
        .bind(id)
        .bind(sender.account)
        .bind(now.as_unix_micros())
        .bind(sender.member)
        .fetch_optional(tx.conn())
        .await?)
}

/// Locks the open session `id` for the rest of the transaction; `false` when there is no open row.
pub(crate) async fn lock_open(tx: &mut DbTx, account: Uuid, id: Uuid) -> Result<bool, DbError> {
    let row: Option<i32> = sqlx::query_scalar(LOCK_OPEN)
        .bind(id)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?;
    Ok(row.is_some())
}

/// Turns the open session `id` into the committed-key record of `revision`; returns the rows written, 0 or 1.
pub(crate) async fn mark_committed(
    tx: &mut DbTx,
    account: Uuid,
    id: Uuid,
    revision: Uuid,
    expires_at: Timestamp,
) -> Result<u64, DbError> {
    let done = sqlx::query(MARK_COMMITTED)
        .bind(id)
        .bind(account)
        .bind(revision)
        .bind(expires_at.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected())
}
