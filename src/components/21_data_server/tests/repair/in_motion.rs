//! AC-6: uploads and files being collected are never listed as needing repair, never taken as a repair, and a data
//! server's copy of a file being collected is never checked or reported damaged.

use contracts::{CopySource as _, GcReason, RepairIntake as _, RepairIntakeError};
use uuid::Uuid;

use crate::copy_support::{Env, data};
use crate::link::body;
use crate::support::{copy_all, copy_file, engine, flip, on_disk, self_check};

#[tokio::test]
async fn uploads_and_collected_files_are_not_repair_needs_and_offers_for_them_are_refused() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let uploading = env.uploading(40_000).await;
    let retained = env.committed(&data(50, 30_000)).await;
    let collected = env.committed(&data(51, 30_000)).await;
    let damaged = env.committed(&data(52, 30_000)).await;
    copy_all(&env, &ds).await;
    env.queue(retained, GcReason::Deleted).await;
    env.queue(collected, GcReason::AccountDeleted).await;
    for blob_id in [uploading, retained, collected, damaged] {
        env.mark_unavailable(blob_id).await;
    }
    let copy = on_disk(&copy_file(&ds, collected));

    // Act
    let needs = env
        .main
        .source
        .needs_repair(ds.id, None, 10)
        .await
        .expect("needs");
    let for_unknown = env
        .main
        .source
        .needs_repair(Uuid::new_v4(), None, 10)
        .await
        .expect("needs of an unknown data server");
    let mut refused = Vec::new();
    for blob_id in [uploading, retained, collected] {
        let offer = env
            .main
            .intake
            .offer(ds.id, blob_id, copy.len() as u64, body(&copy))
            .await;
        refused.push(matches!(offer, Err(RepairIntakeError::NotEligible)));
    }

    // Assert
    let listed: Vec<Uuid> = needs.items.iter().map(|need| need.blob_id).collect();
    assert_eq!(listed, vec![damaged], "only the committed, marked file");
    assert_eq!(needs.next, None);
    assert!(for_unknown.items.is_empty());
    assert_eq!(refused, vec![true, true, true]);
    drop(ds);
    env.finish().await;
}

#[tokio::test]
async fn a_damaged_copy_of_a_file_being_collected_is_not_checked_reported_or_fetched() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let collected = env.committed(&data(53, 40_000)).await;
    copy_all(&env, &ds).await;
    env.queue(collected, GcReason::AccountDeleted).await;
    flip(&copy_file(&ds, collected));
    let damaged_copy = on_disk(&copy_file(&ds, collected));
    ds.link.clear_ranges();
    let engine = engine(&env, &ds);

    // Act
    let checked = self_check(&engine).await;

    // Assert
    assert_eq!(
        (checked.checked, checked.damaged, checked.refetched),
        (0, 0, 0)
    );
    assert!(ds.link.fetched_ids().is_empty());
    assert_eq!(
        on_disk(&copy_file(&ds, collected)),
        damaged_copy,
        "left to the removals"
    );
    drop((engine, ds));
    env.finish().await;
}
