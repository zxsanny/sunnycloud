//! AC-1: planning is pure.

use contracts::{BlobError, BlobWriter};
use uuid::Uuid;

use crate::writer::support::{MIB, Rig};

/// AC-1: planning is pure. One rig, one case after the other: a plan returns id, key and master key id and creates no
/// file and no row; two plans differ in id and wrapped key; a negative size and a size past the chunk counter are out
/// of range; a plan without a loaded keyring is key unavailable.
#[tokio::test]
async fn plan_is_pure_two_plans_differ_bad_sizes_are_out_of_range_and_an_unloaded_keyring_is_key_unavailable()
 {
    // Arrange
    let rig = Rig::new().await;
    let account = Uuid::new_v4();
    let unloaded = rig.unloaded_writer();

    // Act
    let plan = rig
        .writer
        .plan(Uuid::new_v4(), 5 * MIB as i64)
        .expect("plan");
    let files_created = rig.path(plan.blob_id).exists();
    let folder_created = rig.volume.join("blobs").exists();
    let rows = rig.rows_for(plan.blob_id).await;
    let first = rig.writer.plan(account, 1).expect("plan");
    let second = rig.writer.plan(account, 1).expect("plan");
    let negative = rig.writer.plan(Uuid::new_v4(), -1);
    let huge = rig.writer.plan(Uuid::new_v4(), i64::MAX);
    let unloaded_plan = unloaded.plan(Uuid::new_v4(), 1);

    // Assert
    assert_eq!(plan.blob_id.get_version_num(), 4, "plan returns id and key");
    assert_eq!(plan.master_key_id, 1, "plan returns id and key");
    assert_eq!(
        plan.wrapped_key.len(),
        24 + 32 + 16,
        "plan returns id and key"
    );
    assert!(!files_created, "plan creates no file");
    assert!(!folder_created, "no folder was created");
    assert_eq!(rows, 0, "plan creates no row");
    assert_ne!(first.blob_id, second.blob_id, "two plans differ");
    assert_ne!(first.wrapped_key, second.wrapped_key, "two plans differ");
    assert!(
        matches!(negative, Err(BlobError::OutOfRange)),
        "a negative size is out of range"
    );
    assert!(
        matches!(huge, Err(BlobError::OutOfRange)),
        "a size past the chunk counter is out of range"
    );
    assert!(
        matches!(unloaded_plan, Err(BlobError::KeyUnavailable)),
        "plan without a loaded keyring"
    );
    drop(unloaded);
    rig.finish().await;
}
