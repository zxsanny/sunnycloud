//! AC-2: of a flipped bit, a missing last chunk, extra bytes, another file's bytes and a correct copy, only the
//! correct copy passes, and a rejected candidate changes nothing. AC-4: a held file that passes is never replaced.

use std::fs;
use std::os::unix::fs::MetadataExt;

use contracts::{BlobRef, OfferOutcome, StoredBlobs as _, StoredCheck};

use crate::stored::kit::{data_server, folder_names, offer};
use crate::stored::support::{Rig, data};

/// 5 chunks; the last holds 4 Ki of plaintext.
const SIZE: usize = 4 * 65_536 + 4096;

struct Candidates {
    good: Vec<u8>,
    bad: Vec<(&'static str, Vec<u8>)>,
}

async fn candidates(rig: &Rig) -> (BlobRef, Candidates) {
    let blob = rig.store(&data(0x21, SIZE)).await;
    let other = rig.store(&data(0x22, SIZE)).await;
    let good = fs::read(rig.path(blob.blob_id)).expect("stored file");
    let mut flipped = good.clone();
    flipped[64 + 2 * 65_552 + 100] ^= 0x01;
    let without_last = good[..good.len() - (4096 + 16)].to_vec();
    let mut longer = good.clone();
    longer.push(0);
    let other_bytes = fs::read(rig.path(other.blob_id)).expect("other file");
    let bad = vec![
        ("flipped bit", flipped),
        ("missing last chunk", without_last),
        ("extra bytes", longer),
        ("another file", other_bytes),
    ];
    (blob, Candidates { good, bad })
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_correct_copy_passes_its_check() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let (blob, candidates) = candidates(&rig).await;
    let mut verdicts = Vec::new();

    // Act
    for (what, bytes) in &candidates.bad {
        fs::write(rig.path(blob.blob_id), bytes).expect("damaged held file");
        verdicts.push((*what, stored.check_held(&blob).await.expect("checked")));
    }
    fs::write(rig.path(blob.blob_id), &candidates.good).expect("good held file");
    let good = stored.check_held(&blob).await.expect("checked");

    // Assert
    for (what, verdict) in verdicts {
        assert_eq!(verdict, StoredCheck::Failed, "{what}");
    }
    assert_eq!(good, StoredCheck::Passed);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_candidate_changes_nothing_and_the_correct_one_replaces_a_damaged_file() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let (blob, candidates) = candidates(&rig).await;
    let damaged = candidates.bad[0].1.clone();
    fs::write(rig.path(blob.blob_id), &damaged).expect("damaged held file");
    let names = folder_names(&rig, blob.blob_id);
    let mut outcomes = Vec::new();

    // Act
    for (what, bytes) in &candidates.bad {
        let outcome = offer(&stored, &blob, bytes).await.expect("offered");
        let unchanged = fs::read(rig.path(blob.blob_id)).expect("held file") == damaged;
        outcomes.push((*what, outcome, unchanged, folder_names(&rig, blob.blob_id)));
    }
    let repaired = offer(&stored, &blob, &candidates.good)
        .await
        .expect("offered");

    // Assert
    for (what, outcome, unchanged, after) in outcomes {
        assert_eq!(outcome, OfferOutcome::Rejected, "{what}");
        assert!(unchanged, "{what} changed the held file");
        assert_eq!(after, names, "{what} left a file behind");
    }
    assert_eq!(repaired, OfferOutcome::Installed);
    assert_eq!(
        fs::read(rig.path(blob.blob_id)).expect("held file"),
        candidates.good
    );
    assert_eq!(folder_names(&rig, blob.blob_id), names);
    assert_eq!(rig.findings(blob.blob_id).await, 0);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_file_that_passes_is_kept_whatever_is_offered() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let (blob, candidates) = candidates(&rig).await;
    let inode = fs::metadata(rig.path(blob.blob_id)).expect("held").ino();

    // Act
    let same = offer(&stored, &blob, &candidates.good)
        .await
        .expect("offered");
    let other = offer(&stored, &blob, &candidates.bad[3].1)
        .await
        .expect("offered");

    // Assert
    assert_eq!(same, OfferOutcome::KeptHeld);
    assert_eq!(other, OfferOutcome::KeptHeld);
    let held = fs::metadata(rig.path(blob.blob_id)).expect("held");
    assert_eq!(held.ino(), inode);
    assert_eq!(
        fs::read(rig.path(blob.blob_id)).expect("held file"),
        candidates.good
    );
    drop(stored);
    rig.finish().await;
}
