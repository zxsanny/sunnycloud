//! The statements that keep a member of a share inside the shared item (ADR-020). Row-level security runs as the
//! owner on these calls and does not tell the shared item from the rest of the tree.

use contracts::NodeView;
use sc_db::{DbError, DbTx};
use sqlx::Row;
use uuid::Uuid;

use crate::node_repo::node_view;

// The whole chain up to the root: the shared item is in it, and nothing in it is deleted or in a vault. A deleted
// folder above the shared item ends the share's reach at once, before the cascade marks the item itself.
const IN_REACH: &str = "WITH RECURSIVE chain (id, parent_id, closed) AS ( \
    SELECT id, parent_id, deleted_at IS NOT NULL OR vault_id IS NOT NULL FROM nodes \
    WHERE id = $1 AND account_id = $3 \
    UNION ALL \
    SELECT n.id, n.parent_id, n.deleted_at IS NOT NULL OR n.vault_id IS NOT NULL \
    FROM nodes n JOIN chain c ON n.id = c.parent_id WHERE n.account_id = $3) \
    SELECT COALESCE(bool_or(id = $2) AND NOT bool_or(closed), false) FROM chain";

// As `IN_REACH`, but what lies below the shared item may be deleted.
const SAVEABLE: &str = "WITH RECURSIVE chain (id, parent_id, at_top, refused) AS ( \
    SELECT id, parent_id, id = $2, vault_id IS NOT NULL OR (id = $2 AND deleted_at IS NOT NULL) FROM nodes \
    WHERE id = $1 AND account_id = $3 \
    UNION ALL \
    SELECT n.id, n.parent_id, c.at_top OR n.id = $2, \
    n.vault_id IS NOT NULL OR ((c.at_top OR n.id = $2) AND n.deleted_at IS NOT NULL) \
    FROM nodes n JOIN chain c ON n.id = c.parent_id WHERE n.account_id = $3) \
    SELECT COALESCE(bool_or(at_top) AND NOT bool_or(refused), false) FROM chain";

// Walks down the live folders and stops at a vault root.
const VAULT_BELOW: &str = "WITH RECURSIVE below (id, vault_id) AS ( \
    SELECT id, vault_id FROM nodes WHERE id = $1 AND account_id = $2 \
    UNION ALL \
    SELECT n.id, n.vault_id FROM nodes n JOIN below b ON n.parent_id = b.id \
    WHERE n.account_id = $2 AND n.kind = 'folder' AND n.deleted_at IS NULL AND b.vault_id IS NULL) \
    SELECT EXISTS (SELECT 1 FROM below WHERE vault_id IS NOT NULL)";

// System scope: the pairs belong to several accounts. Every join after the pair names the account.
const LIVE_TOPS: &str = "WITH RECURSIVE chain (top, account_id, parent_id, closed) AS ( \
    SELECT n.id, n.account_id, n.parent_id, n.deleted_at IS NOT NULL OR n.vault_id IS NOT NULL \
    FROM unnest($1::uuid[], $2::uuid[]) AS wanted (account_id, id) \
    JOIN nodes n ON n.id = wanted.id AND n.account_id = wanted.account_id \
    UNION ALL \
    SELECT c.top, n.account_id, n.parent_id, n.deleted_at IS NOT NULL \
    FROM chain c JOIN nodes n ON n.id = c.parent_id AND n.account_id = c.account_id) \
    SELECT n.parent_id, n.kind, n.name, n.deleted_at IS NOT NULL, n.current_revision_id, \
    r.size, r.content_hash, r.media_type, \
    (extract(epoch FROM r.client_mtime) * 1000000)::bigint, \
    (extract(epoch FROM n.created_at) * 1000000)::bigint, \
    (extract(epoch FROM n.updated_at) * 1000000)::bigint, n.seq, n.id, n.vault_id IS NOT NULL AS in_vault \
    FROM nodes n LEFT JOIN revisions r ON r.id = n.current_revision_id AND r.account_id = n.account_id \
    WHERE n.id IN (SELECT top FROM chain GROUP BY top HAVING NOT bool_or(closed))";

/// Whether `node` is the live `top` or a live node below it, outside every vault.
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

/// Whether `node` is the live `top` or a node below it, deleted or not, outside every vault.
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

/// Whether a live vault lies below `node`.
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
