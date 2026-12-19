//! The statements that keep a member of a share inside the shared item (ADR-020). Row-level security runs as the
//! owner on these calls and does not tell the shared item from the rest of the tree.

use std::collections::HashMap;

use contracts::{FolderWatch, NodeView, Seq, SharedScope};
use sc_db::{DbError, DbTx};
use sqlx::Row;
use uuid::Uuid;

use crate::node_repo::{file_hash, node_view};

// The vault of the shared item ($2) when it is a vault root, whose parent is outside every vault (ADR-021): a member
// of that share reaches the vault's nodes. NULL for any other item, also for a node inside a vault, which then closes
// its own reach.
macro_rules! shared_vault {
    () => {
        "shared_vault (id) AS (SELECT (SELECT t.vault_id FROM nodes t \
         JOIN nodes p ON p.id = t.parent_id AND p.account_id = t.account_id \
         WHERE t.id = $2 AND t.account_id = $3 AND p.vault_id IS NULL)) "
    };
}

// The whole chain up to the root: the shared item ($2) is in it, and nothing in it is deleted or in a vault other than
// the shared one. A deleted folder above the shared item ends the share's reach at once, before the cascade marks the
// item itself.
macro_rules! reach {
    () => {
        concat!(
            "WITH RECURSIVE ",
            shared_vault!(),
            ", chain (id, parent_id, closed) AS ( \
             SELECT id, parent_id, deleted_at IS NOT NULL OR vault_id IS DISTINCT FROM (SELECT id FROM shared_vault) \
             AND vault_id IS NOT NULL FROM nodes \
             WHERE id = $1 AND account_id = $3 \
             UNION ALL \
             SELECT n.id, n.parent_id, n.deleted_at IS NOT NULL \
             OR n.vault_id IS DISTINCT FROM (SELECT id FROM shared_vault) AND n.vault_id IS NOT NULL \
             FROM nodes n JOIN chain c ON n.id = c.parent_id WHERE n.account_id = $3), \
             reach (ok) AS (SELECT COALESCE(bool_or(id = $2) AND NOT bool_or(closed), false) FROM chain) "
        )
    };
}

// The columns that `node_view` reads, then the id.
macro_rules! view_columns {
    () => {
        "n.parent_id, n.kind, n.name, n.deleted_at IS NOT NULL, n.current_revision_id, \
         r.size, r.content_hash, r.media_type, \
         (extract(epoch FROM r.client_mtime) * 1000000)::bigint, \
         (extract(epoch FROM n.created_at) * 1000000)::bigint, \
         (extract(epoch FROM n.updated_at) * 1000000)::bigint, n.seq, n.id, n.vault_id IS NOT NULL AS in_vault "
    };
}

const IN_REACH: &str = concat!(reach!(), "SELECT ok FROM reach");

// One statement, so that the items and the newest change are of one moment. No row: not a live folder in the reach.
const WATCHED_ITEMS: &str = concat!(
    reach!(),
    "SELECT (SELECT COALESCE(max(seq), 0) FROM nodes WHERE account_id = $3), n.id, r.content_hash \
     FROM reach JOIN nodes folder ON reach.ok \
     AND folder.id = $1 AND folder.account_id = $3 AND folder.kind = 'folder' \
     LEFT JOIN nodes n ON n.parent_id = folder.id AND n.account_id = folder.account_id \
     AND n.deleted_at IS NULL AND n.vault_id IS NOT DISTINCT FROM (SELECT id FROM shared_vault) \
     LEFT JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id LIMIT $4"
);

// One statement, so that the reach is checked on the very rows it returns. Of a node that is not in the folder only the
// id, the number of the change and whether it was deleted there leave the database. No row: the folder is out of reach.
// A folder becomes a vault without a change number, so the vaults in the folder are named each time. Nodes that share a
// number stay together, because the next call starts after the last one.
const CHANGED_SINCE: &str = concat!(
    reach!(),
    "SELECT ",
    view_columns!(),
    ", c.id AS changed_id, c.seq AS changed_seq, \
     COALESCE(c.parent_id = $1 AND c.deleted_at IS NOT NULL \
     AND c.vault_id IS NOT DISTINCT FROM (SELECT id FROM shared_vault), false) AS deleted_here, \
     ARRAY(SELECT v.id FROM nodes v WHERE v.parent_id = $1 AND v.account_id = $3 \
     AND v.vault_id IS DISTINCT FROM (SELECT id FROM shared_vault)) AS vaults \
     FROM reach LEFT JOIN nodes c ON c.account_id = $3 AND c.seq > $4 \
     LEFT JOIN nodes n ON n.id = c.id AND n.account_id = c.account_id AND n.parent_id = $1 \
     AND n.deleted_at IS NULL AND n.vault_id IS NOT DISTINCT FROM (SELECT id FROM shared_vault) \
     LEFT JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id \
     WHERE reach.ok ORDER BY c.seq FETCH FIRST $5 ROWS WITH TIES"
);

// As `IN_REACH`, but what lies below the shared item may be deleted.
const SAVEABLE: &str = concat!(
    "WITH RECURSIVE ",
    shared_vault!(),
    ", chain (id, parent_id, at_top, refused) AS ( \
    SELECT id, parent_id, id = $2, \
    vault_id IS DISTINCT FROM (SELECT id FROM shared_vault) AND vault_id IS NOT NULL \
    OR (id = $2 AND deleted_at IS NOT NULL) FROM nodes \
    WHERE id = $1 AND account_id = $3 \
    UNION ALL \
    SELECT n.id, n.parent_id, c.at_top OR n.id = $2, \
    n.vault_id IS DISTINCT FROM (SELECT id FROM shared_vault) AND n.vault_id IS NOT NULL \
    OR ((c.at_top OR n.id = $2) AND n.deleted_at IS NOT NULL) \
    FROM nodes n JOIN chain c ON n.id = c.parent_id WHERE n.account_id = $3) \
    SELECT COALESCE(bool_or(at_top) AND NOT bool_or(refused), false) FROM chain"
);

// Walks down the live folders and stops at a vault root. A node inside a vault has no other vault below it (a vault
// root is never inside a vault), so the vault of the node itself does not count.
const VAULT_BELOW: &str = "WITH RECURSIVE below (id, vault_id) AS ( \
    SELECT id, vault_id FROM nodes WHERE id = $1 AND account_id = $2 \
    UNION ALL \
    SELECT n.id, n.vault_id FROM nodes n JOIN below b ON n.parent_id = b.id \
    WHERE n.account_id = $2 AND n.kind = 'folder' AND n.deleted_at IS NULL AND b.vault_id IS NULL) \
    SELECT EXISTS (SELECT 1 FROM below WHERE vault_id IS NOT NULL AND id <> $1)";

// System scope: the pairs belong to several accounts. Every join after the pair names the account. A shared item in a
// vault is a top only when it is the vault root (its parent is outside every vault, ADR-021).
const LIVE_TOPS: &str = concat!(
    "WITH RECURSIVE chain (top, account_id, parent_id, closed) AS ( \
    SELECT n.id, n.account_id, n.parent_id, n.deleted_at IS NOT NULL OR n.vault_id IS NOT NULL \
    AND NOT EXISTS (SELECT 1 FROM nodes p \
    WHERE p.id = n.parent_id AND p.account_id = n.account_id AND p.vault_id IS NULL) \
    FROM unnest($1::uuid[], $2::uuid[]) AS wanted (account_id, id) \
    JOIN nodes n ON n.id = wanted.id AND n.account_id = wanted.account_id \
    UNION ALL \
    SELECT c.top, n.account_id, n.parent_id, n.deleted_at IS NOT NULL \
    FROM chain c JOIN nodes n ON n.id = c.parent_id AND n.account_id = c.account_id) SELECT ",
    view_columns!(),
    "FROM nodes n LEFT JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id \
    WHERE n.id IN (SELECT top FROM chain GROUP BY top HAVING NOT bool_or(closed))"
);

/// Whether `node` is the live `top` or a live node below it, outside every vault but the shared vault root's own.
pub(crate) async fn in_reach(
    tx: &mut DbTx,
    owner: Uuid,
    top: Uuid,
    node: Uuid,
) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(IN_REACH)
        .bind(node)
        .bind(top)
        .bind(owner)
        .fetch_one(tx.conn())
        .await?)
}

/// Whether `node` is the live `top` or a node below it, deleted or not, outside every vault but the shared vault
/// root's own.
pub(crate) async fn saveable(
    tx: &mut DbTx,
    owner: Uuid,
    top: Uuid,
    node: Uuid,
) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(SAVEABLE)
        .bind(node)
        .bind(top)
        .bind(owner)
        .fetch_one(tx.conn())
        .await?)
}

/// Whether a live vault lies below `node`, other than the one `node` is in.
pub(crate) async fn vault_below(tx: &mut DbTx, owner: Uuid, node: Uuid) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(VAULT_BELOW)
        .bind(node)
        .bind(owner)
        .fetch_one(tx.conn())
        .await?)
}

/// The live nodes among the pairs `(owners[i], nodes[i])`.
pub(crate) async fn live_tops(
    tx: &mut DbTx,
    owners: &[Uuid],
    nodes: &[Uuid],
) -> Result<Vec<NodeView>, DbError> {
    let rows = sqlx::query(LIVE_TOPS)
        .bind(owners)
        .bind(nodes)
        .fetch_all(tx.conn())
        .await?;
    rows.iter()
        .map(|row| node_view(row.try_get(12)?, row))
        .collect()
}

/// The folder that a member's page has open.
pub(crate) struct WatchedFolder {
    owner: Uuid,
    top: Uuid,
    folder: Uuid,
}

impl WatchedFolder {
    pub(crate) fn new(scope: &SharedScope, folder: Uuid) -> Self {
        WatchedFolder {
            owner: scope.owner(),
            top: scope.top(),
            folder,
        }
    }
}

/// A node of the owner that changed. `here` is the node itself only when it is in the open folder now.
pub(crate) struct ChangedNode {
    pub id: Uuid,
    pub seq: Seq,
    pub deleted_here: bool,
    pub here: Option<NodeView>,
}

/// What [`changed_since`] read.
pub(crate) struct ChangedNodes {
    pub nodes: Vec<ChangedNode>,
    /// The vaults that lie in the open folder now.
    pub vaults: Vec<Uuid>,
}

/// The items of the folder and the owner's newest change, of one moment; at most one item more than `limit`. `None`
/// when it is not a live folder in the reach.
pub(crate) async fn watched_items(
    tx: &mut DbTx,
    folder: &WatchedFolder,
    limit: usize,
) -> Result<Option<FolderWatch>, DbError> {
    let rows = sqlx::query(WATCHED_ITEMS)
        .bind(folder.folder)
        .bind(folder.top)
        .bind(folder.owner)
        .bind(i64::try_from(limit).map_or(i64::MAX, |limit| limit.saturating_add(1)))
        .fetch_all(tx.conn())
        .await?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let mut watch = FolderWatch {
        folder_id: folder.folder,
        seq: first.try_get(0)?,
        items: HashMap::with_capacity(rows.len()),
    };
    for row in &rows {
        // An empty folder is one row without an item.
        if let Some(id) = row.try_get::<Option<Uuid>, _>(1)? {
            let hash: Option<Vec<u8>> = row.try_get(2)?;
            watch.items.insert(id, hash.map(file_hash).transpose()?);
        }
    }
    Ok(Some(watch))
}

/// The first `limit` nodes of the owner that changed after `seq`, in feed order, with all that share the last number.
/// `None` when the folder is not a live one in the reach any more.
pub(crate) async fn changed_since(
    tx: &mut DbTx,
    folder: &WatchedFolder,
    seq: Seq,
    limit: usize,
) -> Result<Option<ChangedNodes>, DbError> {
    let rows = sqlx::query(CHANGED_SINCE)
        .bind(folder.folder)
        .bind(folder.top)
        .bind(folder.owner)
        .bind(seq)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(tx.conn())
        .await?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let vaults = first.try_get("vaults")?;
    let mut nodes = Vec::with_capacity(rows.len());
    for row in &rows {
        // Nothing changed: one row without a node.
        if let Some(id) = row.try_get::<Option<Uuid>, _>("changed_id")? {
            let here = row.try_get::<Option<Uuid>, _>(12)?;
            nodes.push(ChangedNode {
                id,
                seq: row.try_get("changed_seq")?,
                deleted_here: row.try_get("deleted_here")?,
                here: here.map(|id| node_view(id, row)).transpose()?,
            });
        }
    }
    Ok(Some(ChangedNodes { nodes, vaults }))
}
