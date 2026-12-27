//! AZ-4711 (ADR-021): an editor of a shared vault uploads into it. The vault file size limit holds at start, the
//! wrapped file key in `client_meta` is stored with the revision, and the storage is charged to the owner.

use std::sync::Arc;

use contracts::{BatchEntry, ShareRole, SharedUploads, UploadError};
use sc_ids::hash_block;
use sunnycloud_sharing::PgShareGuard;
use sunnycloud_testkit::{envelope, sealed_name};
use sunnycloud_transfer::TransferConfig;
use uuid::Uuid;

use crate::transfer::batch_support::{StagedFile, batch, committed, entry};
use crate::transfer::put_support::{body, content};
use crate::transfer::shared_support::{share, uploads_of};
use crate::transfer::start_support::{MIB, Rig, request, transfer_config};

/// A 1 MiB file (the limit set here), encrypted in chunks of 64 KiB.
const SMALL_LIMIT: i64 = MIB + 256;

#[tokio::test]
async fn an_editor_of_a_shared_vault_is_held_to_the_vault_limit_and_keeps_the_file_key() {
    // Arrange
    let rig = Rig::with_config(TransferConfig {
        max_vault_file_bytes: u64::try_from(MIB).expect("positive limit"),
        ..transfer_config()
    })
    .await;
    let vault = rig.vault_folder("Vault").await;
    let scope = share(&rig, vault, ShareRole::Editor).await;
    let uploads = uploads_of(&rig, Arc::new(PgShareGuard));
    let file = StagedFile {
        key: Uuid::new_v4(),
        name: sealed_name("photo"),
        data: content(3, 4096),
    };
    let used_before = used(&rig).await;

    // Act
    let above = uploads
        .start_upload(
            &scope,
            request(vault, &sealed_name("big"), SMALL_LIMIT + 1, "big"),
        )
        .await;
    let (stream, _) = body(&file.data, 1024);
    uploads
        .stage_small(
            &scope,
            file.key,
            Some(hash_block(&file.data)),
            stream,
            file.data.len() as u64,
        )
        .await
        .expect("stage the vault file");
    let result = uploads
        .commit_batch(
            &scope,
            "Mia",
            batch(
                Uuid::new_v4(),
                vec![BatchEntry {
                    client_meta: Some(envelope('m')),
                    ..entry(&file, vault)
                }],
            ),
        )
        .await
        .expect("commit the vault file");

    // Assert
    assert!(
        matches!(above, Err(UploadError::VaultFileTooLarge)),
        "{above:?}"
    );
    let committed = committed(&result.per_entry[0]);
    let mut conn = rig.owner().await;
    let (meta, owner): (Option<String>, Uuid) = sqlx::query_as(
        "SELECT r.client_meta::text, n.account_id FROM revisions r \
         JOIN nodes n ON n.id = r.node_id WHERE r.id = $1",
    )
    .bind(committed.revision_id)
    .fetch_one(&mut conn)
    .await
    .expect("the stored revision");
    crate::transfer::start_support::close(conn).await;
    let meta: serde_json::Value =
        serde_json::from_str(&meta.expect("client_meta is kept")).expect("client_meta is JSON");
    let expected: serde_json::Value =
        serde_json::from_str(&envelope('m')).expect("the envelope is JSON");
    assert_eq!(meta, expected);
    assert_eq!(owner, rig.account, "the file is the owner's");
    assert_eq!(
        used(&rig).await - used_before,
        i64::try_from(file.data.len()).expect("size"),
        "the owner is charged"
    );
    drop(uploads);
    rig.finish().await;
}

/// The owner's used bytes.
async fn used(rig: &Rig) -> i64 {
    let mut conn = rig.owner().await;
    let used = sqlx::query_scalar("SELECT used_bytes FROM quota WHERE account_id = $1")
        .bind(rig.account)
        .fetch_one(&mut conn)
        .await
        .expect("the owner's quota row");
    crate::transfer::start_support::close(conn).await;
    used
}
