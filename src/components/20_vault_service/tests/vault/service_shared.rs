//! AZ-4712 (ADR-021): a member of a share of the owner's vault root reads the owner's header byte for byte with its
//! `ETag`, and a member's failed unlock is one `vault_failure` event on the owner's vault with the member as actor. A
//! share of any other item is `NotFound` and writes nothing. The scope is what 06's `open` returns.

use contracts::{ShareRole, SharedScope, VaultError, VaultService};
use uuid::Uuid;

use crate::harness::node;
use crate::service_support::Env;

fn scope_of(owner: Uuid, member: Uuid, top: Uuid) -> SharedScope {
    SharedScope::from_share(Uuid::new_v4(), owner, member, top, ShareRole::Viewer)
}

#[tokio::test]
async fn a_member_of_the_vault_root_share_reads_the_owners_header_and_another_share_reads_nothing()
{
    // Arrange
    let mut env = Env::new().await;
    let (owner, vault, etag) = env.account_with_vault(b"the owner's header").await;
    let root = env
        .service
        .get_header(owner, vault)
        .await
        .expect("the owner's header")
        .root_node_id;
    let (member, _) = env.account().await;
    let (_, other_folder) = env.account().await;

    // Act
    let shared = env
        .service
        .get_shared_header(&scope_of(owner, member, root))
        .await;
    let elsewhere = env
        .service
        .get_shared_header(&scope_of(owner, member, other_folder))
        .await;

    // Assert
    let shared = shared.expect("the shared header");
    assert_eq!(shared.vault_id, vault);
    assert_eq!(shared.header.header, b"the owner's header");
    assert_eq!(shared.header.etag, etag);
    assert_eq!(shared.header.root_node_id, root);
    assert!(
        matches!(elsewhere, Err(VaultError::NotFound)),
        "{elsewhere:?}"
    );
    env.finish().await;
}

#[tokio::test]
async fn a_members_failed_unlock_is_one_event_on_the_owners_vault_with_the_member_as_actor() {
    // Arrange
    let mut env = Env::new().await;
    let (owner, vault, _) = env.account_with_vault(b"header").await;
    let root = env
        .service
        .get_header(owner, vault)
        .await
        .expect("the owner's header")
        .root_node_id;
    let (member, other_folder) = env.account().await;

    // Act
    env.service
        .report_shared_unlock_failure(&scope_of(owner, member, root))
        .await
        .expect("report the member's failure");
    let elsewhere = env
        .service
        .report_shared_unlock_failure(&scope_of(owner, member, other_folder))
        .await;

    // Assert
    assert!(
        matches!(elsewhere, Err(VaultError::NotFound)),
        "{elsewhere:?}"
    );
    let rows: Vec<(String, Option<Uuid>, Option<Uuid>)> =
        sqlx::query_as("SELECT event, actor_account_id, subject_id FROM audit_log ORDER BY id")
            .fetch_all(&mut env.probe)
            .await
            .expect("read audit_log");
    assert_eq!(
        rows,
        [("vault_failure".to_owned(), Some(member), Some(vault))]
    );
    env.finish().await;
}

#[tokio::test]
async fn a_member_of_one_vault_reads_that_vaults_header_and_not_another_one_of_the_owner() {
    // Arrange
    let mut env = Env::new().await;
    let (owner, _, _) = env.account_with_vault(b"private").await;
    let root: Uuid =
        sqlx::query_scalar("SELECT id FROM nodes WHERE account_id = $1 AND parent_id IS NULL")
            .bind(owner)
            .fetch_one(&mut env.probe)
            .await
            .expect("the owner's root folder");
    let folder = node(&mut env.probe, owner, root, "folder", "family").await;
    let shared = env
        .service
        .create_vault(owner, b"family", folder)
        .await
        .expect("second vault");
    let (member, _) = env.account().await;

    // Act
    let read = env
        .service
        .get_shared_header(&scope_of(owner, member, folder))
        .await
        .expect("the shared vault's header");

    // Assert
    assert_eq!(read.vault_id, shared.vault_id);
    assert_eq!(read.header.header, b"family");
    env.finish().await;
}
