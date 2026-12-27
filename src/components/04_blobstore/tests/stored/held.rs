//! `held_ids` and `remove_held` (AZ-4514): the installed blob files' ids in id order, a page at a time, staged,
//! parked and foreign names left out; one held copy removed durably, and an absent one is `BlobMissing`.

use std::fs;
use std::sync::Arc;

use contracts::{BlobError, StoredBlobs as _};
use sunnycloud_blobstore::FileStoredBlobs;
use uuid::Uuid;

use crate::stored::kit::{data_server, rig_config};
use crate::stored::support::{Rig, data};

/// Pages of `size` from the start until a short page.
async fn every_page(stored: &FileStoredBlobs, size: u32) -> Vec<Vec<Uuid>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let page = stored.held_ids(after, size).await.expect("held ids");
        let short = page.len() < size as usize;
        after = page.last().copied();
        pages.push(page);
        if short {
            return pages;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn held_ids_come_in_id_order_a_page_at_a_time_without_staged_parked_or_foreign_files() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let mut expected = Vec::new();
    for seed in 0x21..0x26 {
        expected.push(rig.store(&data(seed, 3000)).await.blob_id);
    }
    expected.sort();
    let blob_path = rig.path(expected[0]);
    let folder = blob_path.parent().expect("blob folder");
    let name = expected[0].to_string();
    for extra in [
        format!("{name}.stage-0011223344556677"),
        format!("{name}.gc"),
        "notes.txt".to_owned(),
    ] {
        fs::write(folder.join(extra), b"not a held copy").expect("extra file");
    }

    // Act
    let pages = every_page(&stored, 2).await;

    // Assert
    let sizes: Vec<usize> = pages.iter().map(Vec::len).collect();
    assert_eq!(sizes, vec![2, 2, 1]);
    assert_eq!(pages.concat(), expected);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_volume_holds_no_ids_and_an_absent_root_is_an_error() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let mut config = rig_config(&rig);
    config.blob_root = Some(
        rig._scratch
            .0
            .join("no-such-volume")
            .to_string_lossy()
            .into_owned(),
    );
    let absent = FileStoredBlobs::new(&config, Arc::clone(&rig.keyring)).expect("stored blobs");

    // Act
    let empty = stored.held_ids(None, 10).await;
    let unreadable = absent.held_ids(None, 10).await;

    // Assert
    assert!(empty.expect("held ids").is_empty());
    assert!(
        matches!(unreadable, Err(BlobError::Io(_))),
        "{unreadable:?}"
    );
    drop((stored, absent));
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_copy_is_gone_from_the_volume_and_removing_it_again_is_blob_missing() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let kept = rig.store(&data(0x31, 2000)).await.blob_id;
    let removed = rig.store(&data(0x32, 2000)).await.blob_id;

    // Act
    stored.remove_held(removed).await.expect("removed");
    let again = stored.remove_held(removed).await;

    // Assert
    assert!(matches!(again, Err(BlobError::BlobMissing)), "{again:?}");
    assert!(matches!(
        stored.stored_len(removed).await,
        Err(BlobError::BlobMissing)
    ));
    assert!(stored.stored_len(kept).await.is_ok());
    assert_eq!(
        stored.held_ids(None, 10).await.expect("held ids"),
        vec![kept]
    );
    drop(stored);
    rig.finish().await;
}
