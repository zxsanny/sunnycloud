//! Vault root and vaults per account (AZ-3923) through the real 02 `TreeReader`: AC-3 (the root must be a live,
//! empty folder of the caller other than the account's own root, owner decision 2026-11-13) and AC-7 (one vault
//! per account, owner decision 2026-11-11). Every refusal leaves the account without a vault row.

use contracts::{VaultError, VaultRef, VaultService};
use uuid::Uuid;

use crate::harness::{account_with_root, node, tombstone};
use crate::service_support::Env;

/// AC-3: a foreign, unknown, tombstoned or file root, another account's vault root and the account's own root
/// folder are all `NotFound` and leave the account without a vault row.
#[tokio::test]
async fn a_root_that_is_not_a_live_empty_folder_of_the_caller_is_not_found_and_stores_nothing() {
    // Arrange
    let mut env = Env::new().await;
    let (a, live_folder) = env.account().await;
    let (_, folder_of_b) = env.account().await;
    let root_of_a = node_parent(&mut env, live_folder).await;
    let tombstoned = node(&mut env.probe, a, root_of_a, "folder", "gone").await;
    tombstone(&mut env.probe, tombstoned).await;
    let gone_parent = node(&mut env.probe, a, root_of_a, "folder", "gone-parent").await;
    let under_tombstone = node(&mut env.probe, a, gone_parent, "folder", "child").await;
    tombstone(&mut env.probe, gone_parent).await;
    let file = node(&mut env.probe, a, root_of_a, "file", "file.bin").await;
    let roots = [
        ("folder of b", folder_of_b),
        ("random id", Uuid::new_v4()),
        ("tombstoned folder", tombstoned),
        ("folder under a tombstone", under_tombstone),
        ("file", file),
    ];
    let (owner_of_vault, root_of_vault) = env.account().await;
    let (other, _) = env.account().await;
    env.service
        .create_vault(owner_of_vault, b"H0", root_of_vault)
        .await
        .expect("the vault of the owner");
    let account_root_owner = Uuid::new_v4();
    let account_root = account_with_root(&mut env.probe, account_root_owner).await;

    // Act
    let mut outcomes = Vec::new();
    for (_, root) in roots {
        outcomes.push(env.service.create_vault(a, b"H0", root).await);
    }
    let on_vault_root = env.service.create_vault(other, b"H1", root_of_vault).await;
    let on_unknown = env.service.create_vault(other, b"H1", Uuid::new_v4()).await;
    let on_account_root = env
        .service
        .create_vault(account_root_owner, b"H0", account_root)
        .await;

    // Assert
    for ((case, _), outcome) in roots.iter().zip(outcomes) {
        assert!(
            matches!(outcome, Err(VaultError::NotFound)),
            "{case}: {outcome:?}"
        );
    }
    assert_eq!(
        env.vaults_of(a).await,
        0,
        "foreign, unknown, tombstoned and file roots"
    );
    assert!(
        matches!(on_vault_root, Err(VaultError::NotFound)),
        "another account's vault root: {on_vault_root:?}"
    );
    assert!(
        matches!(on_unknown, Err(VaultError::NotFound)),
        "unknown root after another account's vault root: {on_unknown:?}"
    );
    assert_eq!(
        env.vaults_of(other).await,
        0,
        "another account's vault root"
    );
    assert!(
        matches!(on_account_root, Err(VaultError::NotFound)),
        "the account root folder, even when empty: {on_account_root:?}"
    );
    assert_eq!(
        env.vaults_of(account_root_owner).await,
        0,
        "the account root folder"
    );
    env.finish().await;
}

#[tokio::test]
async fn live_empty_folder_succeeds_and_a_second_vault_on_the_same_root_is_vault_exists() {
    // Arrange
    let mut env = Env::new().await;
    let (a, folder) = env.account().await;

    // Act
    let first = env.service.create_vault(a, b"H0", folder).await;
    let second = env.service.create_vault(a, b"H1", folder).await;

    // Assert
    let first = first.expect("create on a live folder");
    assert!(matches!(second, Err(VaultError::VaultExists)), "{second:?}");
    assert_eq!(env.vaults_of(a).await, 1);
    assert_eq!(env.stored(first.vault_id).await, Some(b"H0".to_vec()));
    env.finish().await;
}

#[tokio::test]
async fn an_account_has_several_vaults_each_with_its_own_header_oldest_first() {
    // Arrange
    let mut env = Env::new().await;
    let (a, folder) = env.account().await;
    let root_of_a = node_parent(&mut env, folder).await;
    let other = node(&mut env.probe, a, root_of_a, "folder", "other").await;
    let first = env
        .service
        .create_vault(a, b"H0", folder)
        .await
        .expect("first vault");
    env.clock.tick(std::time::Duration::from_secs(1));

    // Act
    let second = env
        .service
        .create_vault(a, b"H1", other)
        .await
        .expect("second vault");
    let listed = env.service.list_vaults(a).await.expect("list");

    // Assert
    let expected = [(&first, folder), (&second, other)].map(|(vault, root_node_id)| VaultRef {
        vault_id: vault.vault_id,
        root_node_id,
    });
    assert_eq!(listed, expected);
    assert_eq!(env.stored(first.vault_id).await, Some(b"H0".to_vec()));
    assert_eq!(env.stored(second.vault_id).await, Some(b"H1".to_vec()));
    env.finish().await;
}

#[tokio::test]
async fn a_folder_with_a_live_child_is_vault_exists_and_one_with_only_deleted_children_is_accepted()
{
    // Arrange
    let mut env = Env::new().await;
    let a = Uuid::new_v4();
    let root = account_with_root(&mut env.probe, a).await;
    let full = node(&mut env.probe, a, root, "folder", "full").await;
    node(&mut env.probe, a, full, "file", "plain.txt").await;
    let emptied = node(&mut env.probe, a, root, "folder", "emptied").await;
    let deleted_child = node(&mut env.probe, a, emptied, "file", "old.txt").await;
    tombstone(&mut env.probe, deleted_child).await;

    // Act
    let on_full = env.service.create_vault(a, b"H0", full).await;
    let on_emptied = env.service.create_vault(a, b"H0", emptied).await;

    // Assert
    assert!(
        matches!(on_full, Err(VaultError::VaultExists)),
        "{on_full:?}"
    );
    let created = on_emptied.expect("create on a folder without live children");
    assert_eq!(env.stored(created.vault_id).await, Some(b"H0".to_vec()));
    env.finish().await;
}

/// AZ-4711 check 6 (ADR-021): a shared folder would open the new vault to its members without the owner sharing it.
#[tokio::test]
async fn a_shared_empty_folder_is_vault_exists_until_its_share_ends() {
    // Arrange
    let mut env = Env::new().await;
    let (a, folder) = env.account().await;
    let (member, _) = env.account().await;
    let share = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO node_shares (id, account_id, node_id, member_id, role, created_at) \
         VALUES ($1, $2, $3, $4, 'viewer', 'epoch'::timestamptz)",
    )
    .bind(share)
    .bind(a)
    .bind(folder)
    .bind(member)
    .execute(&mut env.probe)
    .await
    .expect("share the folder");

    // Act
    let while_shared = env.service.create_vault(a, b"H0", folder).await;
    sqlx::query("DELETE FROM node_shares WHERE id = $1")
        .bind(share)
        .execute(&mut env.probe)
        .await
        .expect("end the share");
    let after = env.service.create_vault(a, b"H0", folder).await;

    // Assert
    assert!(
        matches!(while_shared, Err(VaultError::VaultExists)),
        "{while_shared:?}"
    );
    let membership: Option<Uuid> = sqlx::query_scalar("SELECT vault_id FROM nodes WHERE id = $1")
        .bind(folder)
        .fetch_one(&mut env.probe)
        .await
        .expect("read membership");
    let created = after.expect("a vault once the share ended");
    assert_eq!(membership, Some(created.vault_id));
    env.finish().await;
}

/// The parent of `node`, read past the service.
async fn node_parent(env: &mut Env, node: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT parent_id FROM nodes WHERE id = $1")
        .bind(node)
        .fetch_one(&mut env.probe)
        .await
        .expect("read parent")
}
