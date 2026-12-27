//! Delete forever (AZ-4699, ADR-008 decision 5): what an erase removes from the trash, when its content becomes due,
//! what the erase hooks are told, and a folder erased before the cascade reached its contents.

use std::sync::{Arc, Mutex};

use contracts::{ErasedNodesHook, Fault, RestoreError, TrashError, TreeTrash, async_trait};
use sc_db::DbTx;
use uuid::Uuid;

use crate::tree::mutation_support::close;
use crate::tree::restore_support::Restore;
use crate::tree::support::START;
use crate::tree::trash::{cascade, file, listed};

/// Remembers the nodes of every call.
#[derive(Default)]
struct Hook(Mutex<Vec<Vec<Uuid>>>);

#[async_trait]
impl ErasedNodesHook for Hook {
    async fn nodes_erased(
        &self,
        _tx: &mut DbTx,
        _account: Uuid,
        nodes: &[Uuid],
    ) -> Result<(), Fault> {
        let mut nodes = nodes.to_vec();
        nodes.sort();
        self.0.lock().expect("hook calls").push(nodes);
        Ok(())
    }
}

async fn with_hook() -> (Restore, Arc<Hook>) {
    let at = Restore::new().await;
    let hook = Arc::new(Hook::default());
    let restore = at.restore.with_erase_hooks(vec![hook.clone()]);
    (Restore { restore, ..at }, hook)
}

/// When the blob of the node's current revision is due for collection, in microseconds.
async fn due(at: &Restore, node: Uuid) -> i64 {
    let mut admin = at.tree.fixture.db.admin().await;
    let due = sqlx::query_scalar(
        "SELECT (extract(epoch FROM g.due_at) * 1000000)::bigint FROM nodes n \
         JOIN revisions r ON r.id = n.current_revision_id JOIN blob_gc g ON g.blob_id = r.blob_id \
         WHERE n.id = $1",
    )
    .bind(node)
    .fetch_one(&mut admin)
    .await
    .expect("read due time");
    close(admin).await;
    due
}

async fn erased(at: &Restore, nodes: &[Uuid]) -> Vec<bool> {
    let mut admin = at.tree.fixture.db.admin().await;
    let mut marks = Vec::new();
    for &node in nodes {
        marks.push(
            sqlx::query_scalar("SELECT erased FROM nodes WHERE id = $1")
                .bind(node)
                .fetch_one(&mut admin)
                .await
                .expect("read erased"),
        );
    }
    close(admin).await;
    marks
}

#[tokio::test]
async fn an_erased_folder_leaves_the_trash_with_its_contents_and_their_content_is_due_now() {
    // Arrange
    let (at, hook) = with_hook().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    let (a, b) = (file(&at, folder, "a").await, file(&at, folder, "b").await);
    let kept = file(&at, at.tree.root, "kept").await;
    at.delete(folder).await;
    at.delete(kept).await;
    cascade(&at).await;
    let kept_due = due(&at, kept).await;

    // Act
    at.restore
        .erase_from_trash(at.tree.account, folder)
        .await
        .expect("erase");

    // Assert
    assert_eq!(listed(&at).await, [kept]);
    assert_eq!(
        erased(&at, &[folder, a, b, kept]).await,
        [true, true, true, false]
    );
    assert_eq!(
        [due(&at, a).await, due(&at, b).await, due(&at, kept).await],
        [START.as_unix_micros(), START.as_unix_micros(), kept_due]
    );
    let mut nodes = vec![folder, a, b];
    nodes.sort();
    assert_eq!(*hook.0.lock().expect("hook calls"), [nodes]);
    let again = at.restore.restore_from_trash(at.tree.account, folder).await;
    assert!(matches!(again, Err(TrashError::NotFound)), "{again:?}");
    at.finish().await;
}

#[tokio::test]
async fn a_folder_erased_before_the_cascade_reached_its_contents_takes_them_along() {
    // Arrange
    let (at, _hook) = with_hook().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    let a = file(&at, folder, "a").await;
    at.delete(folder).await;

    // Act
    at.restore
        .erase_from_trash(at.tree.account, folder)
        .await
        .expect("erase");
    cascade(&at).await;

    // Assert
    assert_eq!(erased(&at, &[folder, a]).await, [true, true]);
    assert_eq!(due(&at, a).await, START.as_unix_micros());
    assert_eq!(listed(&at).await, Vec::<Uuid>::new());
    at.finish().await;
}

#[tokio::test]
async fn what_was_deleted_with_its_folder_is_not_an_item_to_erase() {
    // Arrange
    let (at, hook) = with_hook().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    let a = file(&at, folder, "a").await;
    at.delete(folder).await;
    cascade(&at).await;

    // Act
    let refused = at.restore.erase_from_trash(at.tree.account, a).await;

    // Assert
    assert!(matches!(refused, Err(TrashError::NotFound)), "{refused:?}");
    assert_eq!(erased(&at, &[folder, a]).await, [false, false]);
    assert!(hook.0.lock().expect("hook calls").is_empty());
    at.finish().await;
}

#[tokio::test]
async fn emptying_the_trash_erases_every_item_and_counts_them() {
    // Arrange
    let (at, _hook) = with_hook().await;
    let folder = at.tree.folder(at.tree.root, "F").await;
    file(&at, folder, "a").await;
    let x = file(&at, at.tree.root, "x").await;
    let y = file(&at, at.tree.root, "y").await;
    let live = file(&at, at.tree.root, "live").await;
    for node in [folder, x, y] {
        at.delete(node).await;
    }
    cascade(&at).await;

    // Act
    let count = at
        .restore
        .empty_trash(at.tree.account)
        .await
        .expect("empty");

    // Assert
    assert_eq!(count, 3);
    assert_eq!(listed(&at).await, Vec::<Uuid>::new());
    assert_eq!(erased(&at, &[live]).await, [false]);
    at.finish().await;
}

#[tokio::test]
async fn an_erased_vault_takes_its_earlier_deleted_members_and_frees_the_slot_for_a_new_vault() {
    // Arrange
    let real = crate::tree::real_support::Real::new().await;
    let vault_root = real.make_folder(real.root, "Vault").await;
    real.create_vault(vault_root).await;
    let inner = real
        .make_folder(vault_root, &sunnycloud_testkit::sealed_name("inner"))
        .await;
    for node in [inner, vault_root] {
        real.service
            .delete_node(real.account, node, None)
            .await
            .expect("delete");
    }
    let registry = sunnycloud_blobstore::BlobRegistry::new(
        &crate::tree::lifecycle_support::config(&real.dir.join("volume")),
        sc_testdb::clock_at_start(),
    )
    .expect("registry");
    let restore = sunnycloud_tree::PgTreeRestore::new(
        real.service.clone(),
        Arc::new(registry),
        crate::tree::restore_support::RETENTION,
        Arc::new(sunnycloud_sharing::PgShareGuard),
    )
    .with_erase_hooks(vec![Arc::new(
        sunnycloud_vault_service::PgVaultLifecycle::new(real.fixture.api.clone()),
    )]);
    let listed_before: Vec<Uuid> = page(&restore, real.account).await;

    // Act
    restore
        .erase_from_trash(real.account, vault_root)
        .await
        .expect("erase");

    // Assert
    assert_eq!(
        listed_before,
        [vault_root],
        "nothing inside a vault is listed"
    );
    assert_eq!(page(&restore, real.account).await, Vec::<Uuid>::new());
    let restored = restore.restore_from_trash(real.account, inner).await;
    assert!(
        matches!(restored, Err(TrashError::NotFound)),
        "{restored:?}"
    );
    let next = real.make_folder(real.root, "New vault").await;
    assert!(
        real.try_create_vault(next).await.is_ok(),
        "the slot is free"
    );
    drop(restore);
    real.finish().await;
}

async fn page(restore: &sunnycloud_tree::PgTreeRestore, account: Uuid) -> Vec<Uuid> {
    restore
        .list_trash(account, None, 100)
        .await
        .expect("list")
        .items
        .iter()
        .map(|item| item.node_id)
        .collect()
}

#[tokio::test]
async fn the_operator_cannot_restore_a_file_the_user_erased() {
    // Arrange
    let (at, _hook) = with_hook().await;
    let gone = file(&at, at.tree.root, "gone").await;
    at.delete(gone).await;
    at.restore
        .erase_from_trash(at.tree.account, gone)
        .await
        .expect("erase");

    // Act
    let restored = at.by_node(gone, START).await;

    // Assert
    assert!(
        matches!(restored, Err(RestoreError::NotFound)),
        "{restored:?}"
    );
    assert_eq!(erased(&at, &[gone]).await, [true]);
    at.finish().await;
}
