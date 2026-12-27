//! Files that moved out (AZ-4746): only a marked file is deleted, one that is still here is simply back, and nothing takes
//! a file that moved out for a lost one.

use std::fs;
use std::sync::Arc;

use contracts::{
    BlobRef, BlobRegistry as _, Due, GcQueue as _, GcReason, MovedFiles as _, OfferOutcome,
    ReinstateOutcome,
};
use sc_db::{RunError, Scope};
use sc_testdb::clock_at_start;
use sunnycloud_blobstore::{
    BlobInventory, BlobVolumeSpace, FileStoredBlobs, GcQueue, MovedOutFiles,
};
use uuid::Uuid;

use crate::stored::kit::{main_server, offer, rig_config};
use crate::stored::moved_system_scope_repo::mark;
use crate::stored::support::{Rig, data};

fn moved_files(rig: &Rig, stored: &FileStoredBlobs) -> MovedOutFiles {
    let space = Arc::new(BlobVolumeSpace::new(&rig_config(rig)));
    stored.moved_files(rig.api.clone(), space)
}

/// (marked unavailable, marked moved out)
async fn marks(rig: &Rig, blob: Uuid) -> (bool, bool) {
    let mut found = [false; 2];
    for (column, is_set) in ["unavailable_at", "moved_out_at"].iter().zip(&mut found) {
        let count = rig
            .db
            .admin_count(&format!(
                "SELECT count(*) FROM blobs WHERE id = '{blob}' AND {column} IS NOT NULL"
            ))
            .await;
        *is_set = count == 1;
    }
    (found[0], found[1])
}

async fn moved_out(rig: &Rig, moved: &MovedOutFiles, seed: u8) -> (BlobRef, Vec<u8>) {
    let blob = rig.store(&data(u64::from(seed), 200_000)).await;
    let stored = fs::read(rig.path(blob.blob_id)).expect("stored file");
    assert!(mark(rig, moved, blob.blob_id).await);
    moved.drop_file(blob.blob_id).await.expect("dropped");
    (blob, stored)
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_marked_file_is_deleted_and_nothing_takes_it_for_lost() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let moved = moved_files(&rig, &stored);
    let kept = rig.store(&data(1, 3000)).await;
    let inventory = BlobInventory::new(&rig_config(&rig), rig.api.clone()).expect("inventory");

    // Act
    moved
        .drop_file(kept.blob_id)
        .await
        .expect("nothing to drop");
    let (away, _) = moved_out(&rig, &moved, 2).await;
    let again = mark(&rig, &moved, away.blob_id).await;
    let read = rig.open(&away, None).await;
    let missing = inventory.scan_page(None, 10).await.expect("page").missing;

    // Assert
    assert!(
        rig.path(kept.blob_id).exists(),
        "a file without the mark stays"
    );
    assert!(!rig.path(away.blob_id).exists());
    assert!(!again, "marked once");
    assert!(read.is_err());
    assert_eq!(missing, Vec::<Uuid>::new());
    assert_eq!(marks(&rig, away.blob_id).await, (false, true));
    drop((stored, moved, inventory));
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_still_here_loses_the_mark_and_stays() {
    // Arrange: the server stopped between the mark and the deletion of one of two files.
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let moved = moved_files(&rig, &stored);
    let (away, _) = moved_out(&rig, &moved, 3).await;
    let here = rig.store(&data(4, 3000)).await;
    assert!(mark(&rig, &moved, here.blob_id).await);

    // Act
    let back = moved.settle().await.expect("settled");
    moved
        .drop_file(here.blob_id)
        .await
        .expect("a late deletion");

    // Assert
    assert_eq!(back, 1);
    assert!(rig.path(here.blob_id).exists());
    assert_eq!(marks(&rig, here.blob_id).await, (false, false));
    assert_eq!(marks(&rig, away.blob_id).await, (false, true));
    drop((stored, moved));
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_good_copy_puts_the_file_back_and_a_wrong_one_does_not() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let moved = moved_files(&rig, &stored);
    let (away, bytes) = moved_out(&rig, &moved, 5).await;
    let mut wrong = bytes.clone();
    wrong[70_000] ^= 1;

    // Act
    let refused = offer(&stored, &away, &wrong).await.expect("offer");
    let still_away = marks(&rig, away.blob_id).await;
    let taken = offer(&stored, &away, &bytes).await.expect("offer");

    // Assert
    assert_eq!(refused, OfferOutcome::Rejected);
    assert_eq!(still_away, (false, true));
    assert_eq!(taken, OfferOutcome::Installed);
    assert_eq!(marks(&rig, away.blob_id).await, (false, false));
    assert!(rig.path(away.blob_id).exists());
    drop((stored, moved));
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_moved_file_comes_back_from_the_trash_and_a_lost_one_does_not() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let moved = moved_files(&rig, &stored);
    let (away, _) = moved_out(&rig, &moved, 6).await;
    let lost = rig.store(&data(7, 3000)).await;
    fs::remove_file(rig.path(lost.blob_id)).expect("lost file");
    let queue = GcQueue::new(&rig_config(&rig), rig.api.clone(), clock_at_start()).expect("queue");
    let mut outcomes = Vec::new();

    // Act
    for blob in [away.blob_id, lost.blob_id] {
        rig.api
            .run(Scope::Account(rig.account), async |tx| {
                queue
                    .schedule_in_tx(tx, blob, GcReason::Deleted, Due::AfterRetention)
                    .await
            })
            .await
            .expect("deleted");
        let outcome: Result<_, RunError<_>> = rig
            .api
            .run(Scope::Account(rig.account), async |tx| {
                rig.registry.reinstate_in_tx(tx, rig.account, blob).await
            })
            .await;
        outcomes.push(outcome.expect("reinstate"));
    }

    // Assert
    assert_eq!(
        outcomes,
        [ReinstateOutcome::Reinstated, ReinstateOutcome::FileMissing]
    );
    assert_eq!(marks(&rig, away.blob_id).await, (false, true));
    drop((stored, moved, queue));
    rig.finish().await;
}

#[tokio::test]
async fn only_files_that_are_really_absent_are_marked() {
    // Arrange
    let rig = Rig::new().await;
    let stored = main_server(&rig);
    let moved = moved_files(&rig, &stored);
    let (here, absent) = (rig.store(&data(1, 9)).await, rig.store(&data(2, 9)).await);
    let away = rig.store(&data(3, 9)).await;
    assert!(mark(&rig, &moved, away.blob_id).await);
    moved.drop_file(away.blob_id).await.expect("dropped");
    std::fs::remove_file(rig.path(absent.blob_id)).expect("absent");
    let ids = [here.blob_id, absent.blob_id, away.blob_id];
    let now = sc_clock::Timestamp::from_unix_micros(1);

    // Act
    let first = moved.mark_absent(&ids, now).await.expect("looked");
    let second = moved.mark_absent(&ids, now).await.expect("looked");
    let left = [
        marks(&rig, here.blob_id).await,
        marks(&rig, absent.blob_id).await,
        marks(&rig, away.blob_id).await,
    ];

    // Assert
    assert_eq!((first, second), (1, 0));
    assert_eq!(left, [(false, false), (true, false), (false, true)]);
    drop((stored, moved));
    rig.finish().await;
}
