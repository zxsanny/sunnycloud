//! Statements of the user trash (ADR-008). Every statement names `account_id`. A trash item is a deleted node whose
//! folder is live or has another `deleted_at`; nothing inside a vault but the vault root is one.

use contracts::NodeKind;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sqlx::Row;
use uuid::Uuid;

use crate::node_repo::kind;

macro_rules! micros {
    ($n:literal) => {
        concat!(
            "'epoch'::timestamptz + $",
            $n,
            "::bigint * interval '1 microsecond'"
        )
    };
}

// A file is listed while its blob still waits in the collection queue, and only until it is due: content deleted
// before a longer retention was set keeps its earlier due time.
const PAGE: &str = concat!(
    "SELECT n.id, n.parent_id, n.kind, n.name, r.size, \
     (extract(epoch FROM n.deleted_at) * 1000000)::bigint, n.vault_id IS NOT NULL, \
     (extract(epoch FROM LEAST(n.deleted_at + $6::bigint * interval '1 microsecond', g.due_at)) * 1000000)::bigint \
     FROM nodes n JOIN nodes p ON p.id = n.parent_id AND p.account_id = n.account_id \
     LEFT JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id AND n.kind = 'file' \
     LEFT JOIN blob_gc g ON g.blob_id = r.blob_id AND g.account_id = n.account_id \
     WHERE n.account_id = $1 AND n.deleted_at IS NOT NULL AND NOT n.erased \
     AND (n.kind = 'folder' OR g.blob_id IS NOT NULL) \
     AND n.deleted_at >= ",
    micros!("2"),
    " AND (p.deleted_at IS NULL OR p.deleted_at <> n.deleted_at) \
     AND (n.vault_id IS NULL OR p.vault_id IS DISTINCT FROM n.vault_id) \
     AND ($3::bigint IS NULL OR (n.deleted_at, n.id) < (",
    micros!("3"),
    ", $4)) ORDER BY n.deleted_at DESC, n.id DESC LIMIT $5"
);

const ITEM: &str = "SELECT n.parent_id, n.name, \
    (extract(epoch FROM n.deleted_at) * 1000000)::bigint, \
    p.deleted_at IS NOT NULL, p.deleted_at IS NOT DISTINCT FROM n.deleted_at, \
    n.vault_id IS NOT NULL AND p.vault_id IS NOT DISTINCT FROM n.vault_id \
    FROM nodes n JOIN nodes p ON p.id = n.parent_id AND p.account_id = n.account_id \
    WHERE n.id = $1 AND n.account_id = $2 AND n.deleted_at IS NOT NULL AND NOT n.erased FOR UPDATE OF n";

// Only folders deleted at the same instant are walked: a child deleted earlier on its own stays in the trash.
const DELETED_WITH: &str = concat!(
    "WITH RECURSIVE sub(id) AS (SELECT $1::uuid UNION ALL \
     SELECT c.id FROM nodes c JOIN sub ON c.parent_id = sub.id \
     WHERE c.account_id = $2 AND c.deleted_at = ",
    micros!("3"),
    ") SELECT n.id, n.kind, r.blob_id, r.size FROM nodes n JOIN sub ON sub.id = n.id \
     LEFT JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id AND n.kind = 'file' \
     WHERE n.account_id = $2 AND n.id <> $1 ORDER BY n.id FOR UPDATE OF n"
);

const REVIVE_ALL: &str = concat!(
    "UPDATE nodes SET deleted_at = NULL, cascade_pending = false, updated_at = ",
    micros!("4"),
    " WHERE account_id = $1 AND id = ANY($2) AND deleted_at = ",
    micros!("3")
);

const REPARENT: &str =
    "UPDATE nodes SET parent_id = $3 WHERE id = $1 AND account_id = $2 AND deleted_at IS NOT NULL";

const NAME: &str = "SELECT name FROM nodes WHERE id = $1 AND account_id = $2";

/// One listed row.
pub(crate) struct TrashRow {
    pub id: Uuid,
    pub parent_id: Uuid,
    pub kind: NodeKind,
    pub name: String,
    pub size: Option<i64>,
    pub deleted_at: Timestamp,
    pub restorable_until: Timestamp,
    pub vault: bool,
}

/// The item a restore names, locked.
pub(crate) struct ItemRow {
    pub parent_id: Uuid,
    pub name: String,
    pub deleted_at: Timestamp,
    pub parent_deleted: bool,
    /// Deleted together with its folder: not an item of its own.
    pub with_parent: bool,
    /// Inside a vault and not its root.
    pub in_vault: bool,
}

/// A node deleted with the item, locked; `content` is a file's current blob and size.
pub(crate) struct WithRow {
    pub id: Uuid,
    pub content: Option<(Uuid, i64)>,
}

pub(crate) async fn page(
    tx: &mut DbTx,
    account: Uuid,
    since: Timestamp,
    retention_micros: i64,
    after: Option<(Timestamp, Uuid)>,
    limit: u32,
) -> Result<Vec<TrashRow>, DbError> {
    let rows = sqlx::query(PAGE)
        .bind(account)
        .bind(since.as_unix_micros())
        .bind(after.map(|(at, _)| at.as_unix_micros()))
        .bind(after.map(|(_, id)| id))
        .bind(i64::from(limit))
        .bind(retention_micros)
        .fetch_all(tx.conn())
        .await?;
    rows.iter()
        .map(|row| {
            Ok(TrashRow {
                id: row.try_get(0)?,
                parent_id: row.try_get(1)?,
                kind: kind(row, 2)?,
                name: row.try_get(3)?,
                size: row.try_get(4)?,
                deleted_at: Timestamp::from_unix_micros(row.try_get(5)?),
                vault: row.try_get(6)?,
                restorable_until: Timestamp::from_unix_micros(row.try_get(7)?),
            })
        })
        .collect()
}

pub(crate) async fn lock_item(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
) -> Result<Option<ItemRow>, DbError> {
    let row = sqlx::query(ITEM)
        .bind(node)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?;
    row.map(|row| {
        Ok(ItemRow {
            parent_id: row.try_get(0)?,
            name: row.try_get(1)?,
            deleted_at: Timestamp::from_unix_micros(row.try_get(2)?),
            parent_deleted: row.try_get(3)?,
            with_parent: row.try_get(4)?,
            in_vault: row.try_get(5)?,
        })
    })
    .transpose()
}

pub(crate) async fn deleted_with(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
    deleted_at: Timestamp,
) -> Result<Vec<WithRow>, DbError> {
    let rows = sqlx::query(DELETED_WITH)
        .bind(node)
        .bind(account)
        .bind(deleted_at.as_unix_micros())
        .fetch_all(tx.conn())
        .await?;
    rows.iter()
        .map(|row| {
            let blob: Option<Uuid> = row.try_get(2)?;
            let size: Option<i64> = row.try_get(3)?;
            Ok(WithRow {
                id: row.try_get(0)?,
                content: blob.zip(size),
            })
        })
        .collect()
}

/// Revives the nodes still deleted at `deleted_at`; the number revived.
pub(crate) async fn revive_all(
    tx: &mut DbTx,
    account: Uuid,
    ids: &[Uuid],
    deleted_at: Timestamp,
    now: Timestamp,
) -> Result<u64, DbError> {
    let done = sqlx::query(REVIVE_ALL)
        .bind(account)
        .bind(ids)
        .bind(deleted_at.as_unix_micros())
        .bind(now.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected())
}

/// Moves a deleted node; its name holds no index entry while it is deleted.
pub(crate) async fn reparent(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
    parent: Uuid,
) -> Result<(), DbError> {
    sqlx::query(REPARENT)
        .bind(node)
        .bind(account)
        .bind(parent)
        .execute(tx.conn())
        .await?;
    Ok(())
}

pub(crate) async fn name(tx: &mut DbTx, account: Uuid, node: Uuid) -> Result<String, DbError> {
    sqlx::query_scalar(NAME)
        .bind(node)
        .bind(account)
        .fetch_one(tx.conn())
        .await
        .map_err(DbError::from)
}

const OWN_CONTENT: &str = "SELECT r.blob_id, r.size FROM nodes n \
    JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id \
    WHERE n.id = $1 AND n.account_id = $2 AND n.kind = 'file'";

/// A file's current blob and size; `None` for a folder.
pub(crate) async fn own_content(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
) -> Result<Option<(Uuid, i64)>, DbError> {
    let row = sqlx::query(OWN_CONTENT)
        .bind(node)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?;
    row.map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
        .transpose()
}

// Every revision's blob still waiting for collection: the current one (queued at the delete) and replaced ones.
const QUEUED_BLOBS: &str = "SELECT r.blob_id FROM revisions r \
    JOIN blob_gc g ON g.blob_id = r.blob_id AND g.account_id = r.account_id \
    WHERE r.account_id = $1 AND r.node_id = ANY($2) ORDER BY r.blob_id";

const MARK_ERASED: &str = "UPDATE nodes SET erased = true WHERE account_id = $1 AND id = ANY($2) AND deleted_at IS NOT NULL";

pub(crate) async fn queued_blobs(
    tx: &mut DbTx,
    account: Uuid,
    nodes: &[Uuid],
) -> Result<Vec<Uuid>, DbError> {
    sqlx::query_scalar(QUEUED_BLOBS)
        .bind(account)
        .bind(nodes)
        .fetch_all(tx.conn())
        .await
        .map_err(DbError::from)
}

pub(crate) async fn mark_erased(
    tx: &mut DbTx,
    account: Uuid,
    nodes: &[Uuid],
) -> Result<(), DbError> {
    sqlx::query(MARK_ERASED)
        .bind(account)
        .bind(nodes)
        .execute(tx.conn())
        .await?;
    Ok(())
}

// Erasing a vault root removes the vault, whose foreign key then clears `vault_id` on every member: a member deleted
// on its own earlier would turn into an ordinary trash item with an encrypted name. So every deleted member goes too.
const VAULT_DELETED: &str = "SELECT n.id FROM nodes n JOIN nodes v ON v.id = $2 AND v.account_id = n.account_id \
    WHERE n.account_id = $1 AND n.vault_id = v.vault_id AND n.deleted_at IS NOT NULL AND n.id <> $2 \
    ORDER BY n.id FOR UPDATE OF n";

/// The other deleted members of the vault `node` belongs to; none when it is in no vault.
pub(crate) async fn vault_deleted(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
) -> Result<Vec<Uuid>, DbError> {
    sqlx::query_scalar(VAULT_DELETED)
        .bind(account)
        .bind(node)
        .fetch_all(tx.conn())
        .await
        .map_err(DbError::from)
}

const ERASED: &str = "SELECT erased FROM nodes WHERE id = $1 AND account_id = $2";

/// Whether the user removed the node from the trash for good; false for an unknown node.
pub(crate) async fn is_erased(tx: &mut DbTx, account: Uuid, node: Uuid) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(ERASED)
        .bind(node)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?
        .unwrap_or(false))
}
