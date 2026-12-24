//! The statements on `share_links` for the owner operations, the visitor's password check and the account erase.
//! Each runs on the caller's transaction in the owner's account scope and names the account, so row-level security
//! and the statement agree. Only the token's hash and the password's PHC string reach this module.

use contracts::UploadAllowance;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sc_ids::TokenHash;
use sqlx::Row;
use uuid::Uuid;

const INSERT: &str = "INSERT INTO share_links \
    (id, account_id, node_id, token_hash, password_hash, expires_at, created_at, upload_limit_bytes) \
    VALUES ($1, $2, $3, $4, $5, \
    'epoch'::timestamptz + $6::bigint * interval '1 microsecond', \
    'epoch'::timestamptz + $7::bigint * interval '1 microsecond', $8)";

// Revoked links are left out: `ShareInfo` cannot show a revocation, and a revoked link never works again.
const LIST: &str = "SELECT id, node_id, (extract(epoch FROM expires_at) * 1000000)::bigint, \
    password_hash IS NOT NULL, (extract(epoch FROM created_at) * 1000000)::bigint, \
    upload_limit_bytes, received_bytes, received_files \
    FROM share_links \
    WHERE account_id = $1 AND revoked_at IS NULL AND ($2::uuid IS NULL OR node_id = $2) \
    ORDER BY created_at, id";

// Only the first revoke matches, so only it returns the node for the audit event.
const REVOKE: &str = "UPDATE share_links \
    SET revoked_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
    WHERE id = $1 AND account_id = $2 AND revoked_at IS NULL \
    RETURNING node_id";

const EXISTS: &str = "SELECT EXISTS (SELECT 1 FROM share_links WHERE id = $1 AND account_id = $2)";

// The account erase (AZ-3702): revoked links go too; `ORDER BY id` makes the batch deterministic.
const DELETE_BATCH: &str = "DELETE FROM share_links WHERE id IN \
    (SELECT id FROM share_links WHERE account_id = $1 ORDER BY id LIMIT $2)";

// The visitor's password check (AZ-3699), after the token lookup named the link and its account; a link revoked
// since then has no password to check.
const PASSWORD_HASH: &str = "SELECT password_hash FROM share_links \
    WHERE id = $1 AND account_id = $2 AND revoked_at IS NULL";

const COUNT: &str = "SELECT count(*) FROM share_links WHERE account_id = $1";

/// A new link row; the plaintext token and password never reach this module.
pub(crate) struct NewLink<'a> {
    pub id: Uuid,
    pub account_id: Uuid,
    pub node_id: Uuid,
    pub token_hash: &'a TokenHash,
    pub password_hash: Option<&'a str>,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub upload_limit: Option<i64>,
}

/// A listed link, without its token hash or password hash.
pub(crate) struct ListedLink {
    pub id: Uuid,
    pub node_id: Uuid,
    pub expires_at_micros: i64,
    pub has_password: bool,
    pub created_at_micros: i64,
    pub upload: Option<UploadAllowance>,
}

/// The upload columns of a row: a link without a limit is a download link.
pub(crate) fn allowance(limit: Option<i64>, received: i64, files: i32) -> Option<UploadAllowance> {
    limit.map(|limit_bytes| UploadAllowance {
        limit_bytes,
        received_bytes: received,
        received_files: files,
    })
}

pub(crate) async fn insert(tx: &mut DbTx, link: &NewLink<'_>) -> Result<(), DbError> {
    sqlx::query(INSERT)
        .bind(link.id)
        .bind(link.account_id)
        .bind(link.node_id)
        .bind(link.token_hash.as_bytes().as_slice())
        .bind(link.password_hash)
        .bind(link.expires_at.as_unix_micros())
        .bind(link.created_at.as_unix_micros())
        .bind(link.upload_limit)
        .execute(tx.conn())
        .await?;
    Ok(())
}

pub(crate) async fn list(
    tx: &mut DbTx,
    account_id: Uuid,
    node_id: Option<Uuid>,
) -> Result<Vec<ListedLink>, DbError> {
    let rows = sqlx::query(LIST)
        .bind(account_id)
        .bind(node_id)
        .fetch_all(tx.conn())
        .await?;
    rows.iter()
        .map(|row| {
            Ok(ListedLink {
                id: row.try_get(0)?,
                node_id: row.try_get(1)?,
                expires_at_micros: row.try_get(2)?,
                has_password: row.try_get(3)?,
                created_at_micros: row.try_get(4)?,
                upload: allowance(row.try_get(5)?, row.try_get(6)?, row.try_get(7)?),
            })
        })
        .collect::<Result<_, sqlx::Error>>()
        .map_err(DbError::from)
}

/// The node of the link when this call revoked it; `None` when the link is already revoked or not the account's.
pub(crate) async fn revoke(
    tx: &mut DbTx,
    account_id: Uuid,
    link_id: Uuid,
    at: Timestamp,
) -> Result<Option<Uuid>, DbError> {
    let node: Option<Uuid> = sqlx::query_scalar(REVOKE)
        .bind(link_id)
        .bind(account_id)
        .bind(at.as_unix_micros())
        .fetch_optional(tx.conn())
        .await?;
    Ok(node)
}

pub(crate) async fn exists(
    tx: &mut DbTx,
    account_id: Uuid,
    link_id: Uuid,
) -> Result<bool, DbError> {
    let found: bool = sqlx::query_scalar(EXISTS)
        .bind(link_id)
        .bind(account_id)
        .fetch_one(tx.conn())
        .await?;
    Ok(found)
}

/// Deletes up to `limit` links of the account, revoked ones included.
pub(crate) async fn delete_batch(
    tx: &mut DbTx,
    account_id: Uuid,
    limit: u32,
) -> Result<(), DbError> {
    sqlx::query(DELETE_BATCH)
        .bind(account_id)
        .bind(i64::from(limit))
        .execute(tx.conn())
        .await?;
    Ok(())
}

pub(crate) async fn count(tx: &mut DbTx, account_id: Uuid) -> Result<i64, DbError> {
    let count: i64 = sqlx::query_scalar(COUNT)
        .bind(account_id)
        .fetch_one(tx.conn())
        .await?;
    Ok(count)
}

/// The PHC string of a live link's password; `None` when the link is revoked, gone or has no password.
pub(crate) async fn password_hash(
    tx: &mut DbTx,
    account_id: Uuid,
    link_id: Uuid,
) -> Result<Option<String>, DbError> {
    let phc: Option<Option<String>> = sqlx::query_scalar(PASSWORD_HASH)
        .bind(link_id)
        .bind(account_id)
        .fetch_optional(tx.conn())
        .await?;
    Ok(phc.flatten())
}

const DELETE_ON_NODES: &str = "DELETE FROM share_links WHERE account_id = $1 AND node_id = ANY($2)";

/// Removes every link of the account on `nodes`.
pub(crate) async fn delete_on_nodes(
    tx: &mut DbTx,
    account: Uuid,
    nodes: &[Uuid],
) -> Result<(), DbError> {
    sqlx::query(DELETE_ON_NODES)
        .bind(account)
        .bind(nodes)
        .execute(tx.conn())
        .await?;
    Ok(())
}

const TAKES_FILES: &str = "SELECT EXISTS (SELECT 1 FROM share_links \
    WHERE id = $1 AND account_id = $2 AND upload_limit_bytes IS NOT NULL AND revoked_at IS NULL \
    AND expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond')";

const RECEIVED: &str = "SELECT upload_limit_bytes, received_bytes, received_files FROM share_links \
    WHERE id = $1 AND account_id = $2";

const ADD_RECEIVED: &str = "UPDATE share_links \
    SET received_bytes = received_bytes + $3, received_files = received_files + 1 \
    WHERE id = $1 AND account_id = $2";

/// Whether the account's link `link` is an upload link that is live at `now`.
pub(crate) async fn takes_files(
    tx: &mut DbTx,
    account: Uuid,
    link: Uuid,
    now: Timestamp,
) -> Result<bool, DbError> {
    let live: bool = sqlx::query_scalar(TAKES_FILES)
        .bind(link)
        .bind(account)
        .bind(now.as_unix_micros())
        .fetch_one(tx.conn())
        .await?;
    Ok(live)
}

pub(crate) async fn received(
    tx: &mut DbTx,
    account: Uuid,
    link: Uuid,
) -> Result<Option<UploadAllowance>, DbError> {
    let row: Option<(Option<i64>, i64, i32)> = sqlx::query_as(RECEIVED)
        .bind(link)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?;
    Ok(row.and_then(|(limit, bytes, files)| allowance(limit, bytes, files)))
}

pub(crate) async fn add_received(
    tx: &mut DbTx,
    account: Uuid,
    link: Uuid,
    size: i64,
) -> Result<(), DbError> {
    sqlx::query(ADD_RECEIVED)
        .bind(link)
        .bind(account)
        .bind(size)
        .execute(tx.conn())
        .await?;
    Ok(())
}
