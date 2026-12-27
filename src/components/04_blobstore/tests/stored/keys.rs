//! AC-7: a record under a master key id the local ring does not hold gives "key not held", for the held file and for
//! a candidate: no finding, no mark, nothing installed, nothing removed, a damaged held file not called damaged. Once
//! a ring that holds the key is loaded, the same checks run normally.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;

use contracts::{OfferOutcome, StoredBlobs as _, StoredCheck};
use sunnycloud_blobstore::FileStoredBlobs;

use crate::stored::kit::{
    data_server, folder_names, keyring_with_second_key, main_server, offer, store_with,
};
use crate::stored::support::{MIB, Rig, data};

#[tokio::test(flavor = "multi_thread")]
async fn a_key_not_held_is_its_own_result_until_the_key_arrives() {
    // Arrange
    let rig = Rig::new().await;
    let (config, with_key) = keyring_with_second_key(&rig).await;
    let blob = store_with(&rig, &config, Arc::clone(&with_key), &data(0x41, MIB + 3)).await;
    let good = fs::read(rig.path(blob.blob_id)).expect("stored file");
    let mut damaged = good.clone();
    damaged[64 + 10] ^= 0x01;
    let without_key = main_server(&rig);
    let names = folder_names(&rig, blob.blob_id);
    let inode = fs::metadata(rig.path(blob.blob_id)).expect("held").ino();

    // Act
    let held = without_key.check_held(&blob).await.expect("checked");
    let offered = offer(&without_key, &blob, &good).await.expect("offered");
    fs::write(rig.path(blob.blob_id), &damaged).expect("damage");
    let damaged_held = without_key.check_held(&blob).await.expect("checked");
    let damaged_offer = offer(&without_key, &blob, &good).await.expect("offered");
    let after_key = FileStoredBlobs::new(&config, with_key)
        .expect("stored blobs")
        .with_unavailable_marks(rig.api.clone());
    let damaged_with_key = after_key.check_held(&blob).await.expect("checked");
    let repaired = offer(&after_key, &blob, &good).await.expect("offered");
    let passed = after_key.check_held(&blob).await.expect("checked");

    // Assert
    assert_eq!(blob.master_key_id, 2);
    assert_eq!(held, StoredCheck::KeyNotHeld);
    assert_eq!(offered, OfferOutcome::KeyNotHeld);
    assert_eq!(damaged_held, StoredCheck::KeyNotHeld);
    assert_eq!(damaged_offer, OfferOutcome::KeyNotHeld);
    assert_eq!(folder_names(&rig, blob.blob_id), names);
    assert_eq!(damaged_with_key, StoredCheck::Failed);
    assert_eq!(repaired, OfferOutcome::Installed);
    assert_eq!(passed, StoredCheck::Passed);
    assert_ne!(
        fs::metadata(rig.path(blob.blob_id)).expect("held").ino(),
        inode
    );
    assert_eq!(rig.findings(blob.blob_id).await, 0);
    assert!(!rig.unavailable(blob.blob_id).await);
    drop((without_key, after_key));
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_file_under_a_key_not_held_installs_nothing() {
    // Arrange
    let rig = Rig::new().await;
    let (config, with_key) = keyring_with_second_key(&rig).await;
    let blob = store_with(&rig, &config, with_key, &data(0x42, 1000)).await;
    let good = fs::read(rig.path(blob.blob_id)).expect("stored file");
    fs::remove_file(rig.path(blob.blob_id)).expect("loss");
    let without_key = data_server(&rig);

    // Act
    let outcome = offer(&without_key, &blob, &good).await.expect("offered");

    // Assert
    assert_eq!(outcome, OfferOutcome::KeyNotHeld);
    assert!(folder_names(&rig, blob.blob_id).is_empty());
    drop(without_key);
    rig.finish().await;
}
