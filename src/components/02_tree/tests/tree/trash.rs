//! The user trash (AZ-4698, ADR-008): what the listing shows and what a restore brings back, on the real tree, the
//! real 04 registry and queue, the real 07a ledger and the real cascade.

use std::sync::Arc;

use contracts::{Placement, TrashError, TreeTrash};
use sunnycloud_sync_feed::PgFeedHorizon;
use sunnycloud_tree::PgTreeMaintenance;
use uuid::Uuid;

use crate::tree::maintenance_support::{config, ledger};
use crate::tree::restore_support::Restore;
use crate::tree::support::START;

pub(crate) const SIZE: i64 = 100;

/// A file of `SIZE` bytes with a blob file, under `parent`.
pub(crate) async fn file(at: &Restore, parent: Uuid, name: &str) -> Uuid {
    let blob = at.blob_with_file().await;
    at.create_at(parent, name, blob, SIZE, START).await.0
}

/// Marks what the deleted folders hold, as the janitor would.
pub(crate) async fn cascade(at: &Restore) {
    let maintenance = PgTreeMaintenance::new(
        at.tree.fixture.api.clone(),
        at.tree.queue.clone(),
        ledger(),
        Arc::new(PgFeedHorizon),
        &config(100, 10),
    );
    while contracts::TreeMaintenance::cascade_batch(&maintenance, START, 100)
        .await
        .expect("cascade")
        > 0
    {}
}

/// Moves a node's deletion one hour back, as if it had been deleted earlier.
async fn deleted_an_hour_earlier(at: &Restore, node: Uuid) {
    at.tree
        .exec(&format!(
            "UPDATE nodes SET deleted_at = deleted_at - interval '1 hour' WHERE id = '{node}'"
        ))
        .await;
}

pub(crate) async fn listed(at: &Restore) -> Vec<Uuid> {
    at.restore
        .list_trash(at.tree.account, None, 100)
        .await
        .expect("list")
        .items
        .iter()
        .map(|item| item.node_id)
        .collect()
}

async fn live(at: &Restore, nodes: &[Uuid]) -> Vec<bool> {
    let mut states = Vec::new();
    for &node in nodes {
        states.push(at.node(node).await.2);
    }
    states
}

#[tokio::test]
async fn a_restored_folder_brings_back_what_was_deleted_with_it_and_not_what_was_deleted_before() {
    // Arrange
    let at = Restore::new().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    let sub = at.tree.folder(folder, "S").await;
    let (a, b, c) = (
        file(&at, folder, "a").await,
        file(&at, folder, "b").await,
        file(&at, sub, "c").await,
    );
    let early = file(&at, folder, "early").await;
    at.delete(early).await;
    deleted_an_hour_earlier(&at, early).await;
    at.delete(folder).await;
    cascade(&at).await;
    let used_before = at.tree.view().await.used;

    // Act
    let listed_before = listed(&at).await;
    let restored = at
        .restore
        .restore_from_trash(at.tree.account, folder)
        .await
        .expect("restore");

    // Assert
    assert_eq!(
        listed_before,
        [folder, early],
        "newest first, contents not listed"
    );
    assert_eq!(restored.placement, Placement::Original);
    assert_eq!(restored.nodes, 5, "F, S, a, b and c");
    assert_eq!(
        live(&at, &[folder, sub, a, b, c, early]).await,
        [true, true, true, true, true, false]
    );
    assert_eq!(at.tree.view().await.used, used_before + 3 * SIZE);
    assert_eq!(
        listed(&at).await,
        [early],
        "the earlier delete stays in the trash"
    );
    at.finish().await;
}

#[tokio::test]
async fn a_restore_over_the_quota_is_refused_and_changes_nothing() {
    // Arrange
    let at = Restore::new().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    file(&at, folder, "a").await;
    at.delete(folder).await;
    cascade(&at).await;
    at.tree
        .exec(&format!(
            "UPDATE quota SET limit_bytes = {} WHERE account_id = '{}'",
            SIZE - 1,
            at.tree.account
        ))
        .await;
    let before = at.snapshot().await;

    // Act
    let refused = at.restore.restore_from_trash(at.tree.account, folder).await;

    // Assert
    assert!(
        matches!(refused, Err(TrashError::QuotaExceeded { needed: SIZE, .. })),
        "{refused:?}"
    );
    assert_eq!(at.snapshot().await, before);
    at.finish().await;
}

#[tokio::test]
async fn a_taken_name_gets_a_conflict_copy_name_and_a_deleted_folder_sends_the_item_to_restored() {
    // Arrange
    let at = Restore::new().await;
    let old = file(&at, at.tree.root, "report").await;
    at.delete(old).await;
    let newer = file(&at, at.tree.root, "report").await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    let inner = file(&at, folder, "inner").await;
    at.delete(inner).await;
    deleted_an_hour_earlier(&at, inner).await;
    at.delete(folder).await;

    // Act
    let renamed = at
        .restore
        .restore_from_trash(at.tree.account, old)
        .await
        .expect("restore old");
    let moved = at
        .restore
        .restore_from_trash(at.tree.account, inner)
        .await
        .expect("restore inner");

    // Assert
    assert_ne!(renamed.name, "report");
    assert_eq!(renamed.placement, Placement::Original);
    assert_eq!(at.node(newer).await.1, "report");
    assert_eq!(moved.placement, Placement::Restored);
    assert_eq!(at.node(inner).await.0, Some(moved.parent_id));
    assert_eq!(at.node(moved.parent_id).await.1, "Restored");
    at.finish().await;
}

#[tokio::test]
async fn what_was_deleted_with_a_folder_is_not_restored_on_its_own() {
    // Arrange
    let at = Restore::new().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    let a = file(&at, folder, "a").await;
    at.delete(folder).await;
    cascade(&at).await;

    // Act
    let refused = at.restore.restore_from_trash(at.tree.account, a).await;

    // Assert
    assert!(matches!(refused, Err(TrashError::NotFound)), "{refused:?}");
    at.finish().await;
}

#[tokio::test]
async fn a_file_is_listed_until_its_content_is_due_and_not_once_it_is_collected() {
    // Arrange
    let at = Restore::new().await;
    let kept = file(&at, at.tree.root, "kept").await;
    let blob = at.blob_with_file().await;
    let (gone, _) = at.create_at(at.tree.root, "gone", blob, SIZE, START).await;
    at.delete(kept).await;
    at.delete(gone).await;
    at.tree
        .exec(&format!(
            "UPDATE blob_gc SET due_at = 'epoch'::timestamptz + interval '1 microsecond' * {} \
             WHERE blob_id IN (SELECT r.blob_id FROM nodes n JOIN revisions r ON r.id = n.current_revision_id \
             WHERE n.id = '{kept}')",
            START.as_unix_micros() + 3_600_000_000
        ))
        .await;
    at.remove_blob_rows(blob).await;

    // Act
    let page = at
        .restore
        .list_trash(at.tree.account, None, 100)
        .await
        .expect("list");

    // Assert
    let items: Vec<(Uuid, i64)> = page
        .items
        .iter()
        .map(|item| (item.node_id, item.restorable_until.as_unix_micros()))
        .collect();
    assert_eq!(items, [(kept, START.as_unix_micros() + 3_600_000_000)]);
    at.finish().await;
}
