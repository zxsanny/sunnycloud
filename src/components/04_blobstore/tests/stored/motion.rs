//! AC-6 as far as 04 owns it: whether a file in motion may be offered at all is the callers' rule (contract
//! `stored-form`), so here a file still being uploaded and one whose file GC already removed are checked and offered
//! against, and nothing is reported as damaged: no audit finding, no unavailable mark, no file installed for a
//! candidate that does not pass.

use std::fs;

use contracts::{
    BlobError, BlobRef, BlobRegistry as _, BlobWriter as _, OfferOutcome, RegisterState,
    StoredBlobs as _, StoredCheck, WrittenBlob, WrittenOrPlanned,
};
use sc_db::Scope;

use crate::stored::kit::{folder_names, main_server, offer};
use crate::stored::support::{MIB, Rig, data};

#[tokio::test(flavor = "multi_thread")]
async fn a_file_being_uploaded_is_never_reported_as_damaged() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let content = data(0x61, 3 * MIB);
    let plan = rig
        .writer
        .plan(rig.account, content.len() as i64)
        .expect("plan");
    let handle = rig
        .writer
        .create_file(plan.clone(), content.len() as i64, false)
        .await
        .expect("file");
    rig.write_blocks(&handle, &content, &[0]).await;
    rig.api
        .run(Scope::Account(rig.account), async |tx| {
            rig.registry
                .register_in_tx(
                    tx,
                    rig.account,
                    WrittenOrPlanned::Written(WrittenBlob {
                        plan: plan.clone(),
                        size: content.len() as i64,
                    }),
                    RegisterState::Uploading,
                )
                .await
        })
        .await
        .expect("uploading row");
    let blob = BlobRef {
        blob_id: plan.blob_id,
        size: content.len() as i64,
        wrapped_key: plan.wrapped_key.clone(),
        master_key_id: plan.master_key_id,
    };
    let partial = fs::read(rig.path(blob.blob_id)).expect("partial file");

    // Act
    let held = stored.check_held(&blob).await.expect("checked");
    let offered = offer(&stored, &blob, &partial).await.expect("offered");

    // Assert
    assert_eq!(held, StoredCheck::Failed);
    assert_eq!(offered, OfferOutcome::Rejected);
    assert_eq!(fs::read(rig.path(blob.blob_id)).expect("file"), partial);
    assert_eq!(rig.findings(blob.blob_id).await, 0);
    assert!(!rig.unavailable(blob.blob_id).await);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_removed_by_collection_is_never_reported_as_damaged() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let blob = rig.store(&data(0x62, MIB)).await;
    let mut wrong = fs::read(rig.path(blob.blob_id)).expect("stored file");
    wrong[64 + 1] ^= 0x01;
    fs::remove_file(rig.path(blob.blob_id)).expect("collected");
    rig.db
        .admin_exec(&format!(
            "UPDATE blobs SET state = 'gc_pending' WHERE id = '{}'",
            blob.blob_id
        ))
        .await;

    // Act
    let held = stored.check_held(&blob).await;
    let offered = offer(&stored, &blob, &wrong).await.expect("offered");

    // Assert
    assert!(matches!(held, Err(BlobError::BlobMissing)));
    assert_eq!(offered, OfferOutcome::Rejected);
    assert!(folder_names(&rig, blob.blob_id).is_empty());
    assert_eq!(rig.findings(blob.blob_id).await, 0);
    assert!(!rig.unavailable(blob.blob_id).await);
    drop(stored);
    rig.finish().await;
}
