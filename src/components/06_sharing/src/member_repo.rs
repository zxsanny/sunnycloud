//! The statements on `node_shares`. Each runs on the caller's transaction and names the owner or the member it acts
//! for, so row-level security and the statement agree.

use contracts::ShareRole;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

// One row per node and member. Returns a row only when the share is new or its role changed.
const GRANT: &str = "INSERT INTO node_shares (id, account_id, node_id, member_id, role, created_at) \
    VALUES ($1, $2, $3, $4, $5, 'epoch'::timestamptz + $6::bigint * interval '1 microsecond') \
    ON CONFLICT (node_id, member_id) DO UPDATE SET role = EXCLUDED.role \
    WHERE node_shares.role <> EXCLUDED.role RETURNING id";

const OF_NODE: &str = "SELECT id, account_id, node_id, member_id, role, \
    (extract(epoch FROM created_at) * 1000000)::bigint \
    FROM node_shares WHERE account_id = $1 AND node_id = $2 ORDER BY created_at, id";

const OF_MEMBER: &str = "SELECT id, account_id, node_id, member_id, role, \
    (extract(epoch FROM created_at) * 1000000)::bigint \
    FROM node_shares WHERE member_id = $1 ORDER BY created_at DESC, id DESC";

const OPEN: &str = "SELECT id, account_id, node_id, member_id, role, \
    (extract(epoch FROM created_at) * 1000000)::bigint \
    FROM node_shares WHERE id = $1 AND member_id = $2";

const END: &str = "DELETE FROM node_shares WHERE account_id = $1 AND node_id = $2 AND member_id = $3 \
    RETURNING id";

const LEAVE: &str = "DELETE FROM node_shares WHERE id = $1 AND member_id = $2 RETURNING node_id";

// Without a row lock: the owner's end of the share must not wait for a write of the member.
const HOLD: &str = "SELECT role FROM node_shares \
    WHERE id = $1 AND account_id = $2 AND member_id = $3 AND node_id = $4";

const IS_SHARED: &str = "SELECT EXISTS (SELECT 1 FROM node_shares WHERE account_id = $1 AND node_id = $2) \
    OR EXISTS (SELECT 1 FROM share_links WHERE account_id = $1 AND node_id = $2 \
    AND upload_limit_bytes IS NOT NULL AND revoked_at IS NULL \
    AND expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond')";

const DELETE_BATCH: &str = "DELETE FROM node_shares WHERE id IN (SELECT id FROM node_shares \
    WHERE account_id = $1 OR member_id = $1 ORDER BY id LIMIT $2)";

const COUNT: &str = "SELECT count(*) FROM node_shares WHERE account_id = $1 OR member_id = $1";

pub(crate) struct StoredShare {
    pub id: Uuid,
    pub owner: Uuid,
    pub node_id: Uuid,
    pub member: Uuid,
    pub role: ShareRole,
    pub created_at: Timestamp,
}

pub(crate) fn role_code(role: ShareRole) -> &'static str {
    match role {
        ShareRole::Viewer => "viewer",
        ShareRole::Editor => "editor",
    }
}

fn role_of(code: &str) -> Result<ShareRole, DbError> {
    match code {
        "viewer" => Ok(ShareRole::Viewer),
        "editor" => Ok(ShareRole::Editor),
        other => Err(DbError::Other(format!("unknown share role {other:?}"))),
    }
}

fn stored(row: &PgRow) -> Result<StoredShare, DbError> {
    Ok(StoredShare {
        id: row.try_get(0)?,
        owner: row.try_get(1)?,
        node_id: row.try_get(2)?,
        member: row.try_get(3)?,
        role: role_of(row.try_get(4)?)?,
        created_at: Timestamp::from_unix_micros(row.try_get(5)?),
    })
}

/// The share's id when this call created it or changed its role; `None` when it already had this role.
pub(crate) async fn grant(tx: &mut DbTx, share: &StoredShare) -> Result<Option<Uuid>, DbError> {
    Ok(sqlx::query_scalar(GRANT)
        .bind(share.id)
        .bind(share.owner)
        .bind(share.node_id)
        .bind(share.member)
        .bind(role_code(share.role))
        .bind(share.created_at.as_unix_micros())
        .fetch_optional(tx.conn())
        .await?)
}

pub(crate) async fn of_node(
    tx: &mut DbTx,
    owner: Uuid,
    node_id: Uuid,
) -> Result<Vec<StoredShare>, DbError> {
    let rows = sqlx::query(OF_NODE)
        .bind(owner)
        .bind(node_id)
        .fetch_all(tx.conn())
        .await?;
    rows.iter().map(stored).collect()
}

pub(crate) async fn of_member(tx: &mut DbTx, member: Uuid) -> Result<Vec<StoredShare>, DbError> {
    let rows = sqlx::query(OF_MEMBER)
        .bind(member)
        .fetch_all(tx.conn())
        .await?;
    rows.iter().map(stored).collect()
}

pub(crate) async fn open(
    tx: &mut DbTx,
    member: Uuid,
    share_id: Uuid,
) -> Result<Option<StoredShare>, DbError> {
    let row = sqlx::query(OPEN)
        .bind(share_id)
        .bind(member)
        .fetch_optional(tx.conn())
        .await?;
    row.as_ref().map(stored).transpose()
}

/// The id of the ended share; `None` when there was none.
pub(crate) async fn end(
    tx: &mut DbTx,
    owner: Uuid,
    node_id: Uuid,
    member: Uuid,
) -> Result<Option<Uuid>, DbError> {
    Ok(sqlx::query_scalar(END)
        .bind(owner)
        .bind(node_id)
        .bind(member)
        .fetch_optional(tx.conn())
        .await?)
}

/// The node of the share the member gave up; `None` when it is not the member's.
pub(crate) async fn leave(
    tx: &mut DbTx,
    member: Uuid,
    share_id: Uuid,
) -> Result<Option<Uuid>, DbError> {
    Ok(sqlx::query_scalar(LEAVE)
        .bind(share_id)
        .bind(member)
        .fetch_optional(tx.conn())
        .await?)
}

/// The share's role now, under a lock that lasts until the transaction ends; `None` when the share is gone.
pub(crate) async fn hold(
    tx: &mut DbTx,
    share_id: Uuid,
    owner: Uuid,
    member: Uuid,
    node_id: Uuid,
) -> Result<Option<ShareRole>, DbError> {
    let code: Option<String> = sqlx::query_scalar(HOLD)
        .bind(share_id)
        .bind(owner)
        .bind(member)
        .bind(node_id)
        .fetch_optional(tx.conn())
        .await?;
    code.as_deref().map(role_of).transpose()
}

/// Whether the owner's node has a share or a live upload link.
pub(crate) async fn is_shared(
    tx: &mut DbTx,
    owner: Uuid,
    node_id: Uuid,
    now: Timestamp,
) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(IS_SHARED)
        .bind(owner)
        .bind(node_id)
        .bind(now.as_unix_micros())
        .fetch_one(tx.conn())
        .await?)
}

/// Deletes up to `limit` shares the account gave or received; returns how many.
pub(crate) async fn delete_batch(tx: &mut DbTx, account: Uuid, limit: u32) -> Result<u32, DbError> {
    let deleted = sqlx::query(DELETE_BATCH)
        .bind(account)
        .bind(i64::from(limit))
        .execute(tx.conn())
        .await?
        .rows_affected();
    Ok(u32::try_from(deleted).unwrap_or(limit))
}

pub(crate) async fn count(tx: &mut DbTx, account: Uuid) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar(COUNT)
        .bind(account)
        .fetch_one(tx.conn())
        .await?)
}

const END_ON_NODES: &str = "DELETE FROM node_shares WHERE account_id = $1 AND node_id = ANY($2)";

/// Ends every member share the owner gave on `nodes`.
pub(crate) async fn end_on_nodes(
    tx: &mut DbTx,
    owner: Uuid,
    nodes: &[Uuid],
) -> Result<(), DbError> {
    sqlx::query(END_ON_NODES)
        .bind(owner)
        .bind(nodes)
        .execute(tx.conn())
        .await?;
    Ok(())
}
