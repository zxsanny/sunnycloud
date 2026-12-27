//! AC-3: an offer cut before its install leaves nothing that counts as present, and a staged file a crash left behind
//! is never read as the blob. AC-5: on the main server a damaged or missing file is repaired, reads back with its
//! original content hash, and its unavailable mark is cleared.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use contracts::{BlobError, OfferOutcome, StoredBlobs as _};

use crate::stored::kit::{
    body, cut_body, data_server, folder_names, main_server, offer, read_stored, stalled_body,
};
use crate::stored::support::{MIB, Rig, consume, data};

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_cut_on_the_way_leaves_nothing_that_counts() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let blob = rig.store(&data(0x31, MIB)).await;
    let good = fs::read(rig.path(blob.blob_id)).expect("stored file");
    fs::remove_file(rig.path(blob.blob_id)).expect("held file removed");
    let len = good.len() as u64;

    // Act
    let cut = stored.offer(&blob, len, cut_body(&good)).await;
    let short = stored
        .offer(&blob, len, body(&good[..good.len() - 1]))
        .await;
    let long = stored
        .offer(&blob, len, body(&[good.as_slice(), &[0]].concat()))
        .await;

    // Assert
    assert!(matches!(cut, Err(BlobError::Io(_))));
    assert!(matches!(short, Err(BlobError::SizeMismatch)));
    assert!(matches!(long, Err(BlobError::SizeMismatch)));
    assert!(folder_names(&rig, blob.blob_id).is_empty());
    assert!(matches!(
        stored.stored_len(blob.blob_id).await,
        Err(BlobError::BlobMissing)
    ));
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_staged_file_left_by_a_crash_does_not_count_and_the_next_offer_installs_durably() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let original = data(0x32, 2 * MIB + 5);
    let blob = rig.store(&original).await;
    let path = rig.path(blob.blob_id);
    let good = fs::read(&path).expect("stored file");
    let mut leftover = path.clone().into_os_string();
    leftover.push(".stage-0011223344556677");
    fs::write(&leftover, &good).expect("staged file of a cut install");
    fs::remove_file(&path).expect("held file removed");

    // Act
    let len_before = stored.stored_len(blob.blob_id).await;
    let check_before = stored.check_held(&blob).await;
    let read_before = rig.open(&blob, None).await;
    let installed = offer(&stored, &blob, &good).await.expect("offered");
    let fresh = data_server(&rig);
    let check_after = fresh.check_held(&blob).await.expect("checked");
    let plain = consume(rig.open(&blob, None).await.expect("readable")).await;

    // Assert
    assert!(matches!(len_before, Err(BlobError::BlobMissing)));
    assert!(matches!(check_before, Err(BlobError::BlobMissing)));
    assert!(matches!(read_before, Err(BlobError::BlobMissing)));
    assert_eq!(installed, OfferOutcome::Installed);
    assert_eq!(check_after, contracts::StoredCheck::Passed);
    assert_eq!(
        read_stored(&fresh, blob.blob_id, None)
            .await
            .expect("stored"),
        good
    );
    assert!(plain.error.is_none());
    assert_eq!(plain.bytes, *original);
    drop((stored, fresh));
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repair_on_the_main_server_restores_the_content_and_clears_the_mark() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let damaged_data = data(0x33, 3 * MIB);
    let missing_data = data(0x34, MIB + 1);
    let damaged = rig.store(&damaged_data).await;
    let missing = rig.store(&missing_data).await;
    let damaged_copy = fs::read(rig.path(damaged.blob_id)).expect("stored file");
    let missing_copy = fs::read(rig.path(missing.blob_id)).expect("stored file");
    let mut bytes = damaged_copy.clone();
    bytes[64 + 3] ^= 0x80;
    fs::write(rig.path(damaged.blob_id), &bytes).expect("damage");
    fs::remove_file(rig.path(missing.blob_id)).expect("loss");
    assert!(rig.open(&damaged, None).await.is_err());
    assert!(rig.open(&missing, None).await.is_err());
    let marked = (
        rig.unavailable(damaged.blob_id).await,
        rig.unavailable(missing.blob_id).await,
    );

    // Act
    let repaired = (
        offer(&stored, &damaged, &damaged_copy)
            .await
            .expect("offered"),
        offer(&stored, &missing, &missing_copy)
            .await
            .expect("offered"),
    );
    let read = (
        consume(rig.open(&damaged, None).await.expect("readable")).await,
        consume(rig.open(&missing, None).await.expect("readable")).await,
    );

    // Assert
    assert_eq!(marked, (true, true));
    assert_eq!(repaired, (OfferOutcome::Installed, OfferOutcome::Installed));
    assert_eq!(
        blake3::hash(&read.0.bytes),
        blake3::hash(damaged_data.as_slice())
    );
    assert_eq!(
        blake3::hash(&read.1.bytes),
        blake3::hash(missing_data.as_slice())
    );
    assert!(!rig.unavailable(damaged.blob_id).await);
    assert!(!rig.unavailable(missing.blob_id).await);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_data_server_installs_without_touching_the_database() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let blob = rig.store(&data(0x35, MIB)).await;
    let good = fs::read(rig.path(blob.blob_id)).expect("stored file");
    fs::remove_file(rig.path(blob.blob_id)).expect("loss");
    assert!(rig.open(&blob, None).await.is_err());

    // Act
    let outcome = offer(&stored, &blob, &good).await.expect("offered");

    // Assert
    assert_eq!(outcome, OfferOutcome::Installed);
    assert!(rig.unavailable(blob.blob_id).await);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_cancelled_mid_transfer_leaves_no_staged_file() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let blob = rig.store(&data(0x36, 3 * MIB)).await;
    let good = fs::read(rig.path(blob.blob_id)).expect("stored file");
    fs::remove_file(rig.path(blob.blob_id)).expect("held file removed");

    let (offered, len) = (blob.clone(), good.len() as u64);
    let offer = tokio::spawn(async move { stored.offer(&offered, len, stalled_body(&good)).await });
    let started = std::time::Instant::now();
    while folder_names(&rig, blob.blob_id).is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no staged file appeared"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Act
    offer.abort();
    let cancelled = offer.await;

    // Assert
    assert!(cancelled.is_err_and(|error| error.is_cancelled()));
    // The job that made the file removes it itself when the cancel came before its answer.
    let cancelled_at = std::time::Instant::now();
    while !folder_names(&rig, blob.blob_id).is_empty() {
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(10),
            "the staged file stays"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_file_that_cannot_be_read_is_replaced_by_a_passing_candidate() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let original = data(0x37, MIB);
    let blob = rig.store(&original).await;
    let path = rig.path(blob.blob_id);
    let good = fs::read(&path).expect("stored file");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).expect("unreadable");
    if fs::File::open(&path).is_ok() {
        // Run as root: a mode-000 file stays readable, so there is no read error to repair.
        drop(stored);
        rig.finish().await;
        return;
    }

    // Act
    let outcome = offer(&stored, &blob, &good).await.expect("offered");
    let read = consume(rig.open(&blob, None).await.expect("readable")).await;

    // Assert
    assert_eq!(outcome, OfferOutcome::Installed);
    assert_eq!(blake3::hash(&read.bytes), blake3::hash(original.as_slice()));
    drop(stored);
    rig.finish().await;
}
