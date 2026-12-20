//! Key-bearing DTOs of the 04 blob store: a redacted `Debug`.

use contracts::{BlobHandle, BlobPlan, MasterKey, SealedSecret};
use uuid::Uuid;

fn plan() -> BlobPlan {
    BlobPlan {
        blob_id: Uuid::from_u128(7),
        wrapped_key: vec![222, 173, 190, 239],
        master_key_id: 1,
    }
}

fn handle() -> BlobHandle {
    BlobHandle {
        plan: plan(),
        plaintext_size: 10,
    }
}

#[test]
fn a_plan_a_handle_and_a_master_key_print_no_key_material() {
    // Arrange
    let planned = plan();
    let key = MasterKey(vec![200, 201, 202]);

    // Act
    let printed = format!("{planned:?} {:?} {key:?}", handle());

    // Assert
    assert!(printed.contains("<redacted>"), "{printed}");
    assert!(!printed.contains("222"), "{printed}");
    assert!(!printed.contains("200"), "{printed}");
}

#[test]
fn sealed_secret_debug_prints_the_key_id_and_length_only() {
    // Arrange
    let sealed = SealedSecret {
        bytes: vec![222, 173, 190, 239],
        master_key_id: 3,
    };

    // Act
    let printed = format!("{sealed:?}");

    // Assert
    assert_eq!(printed, "SealedSecret { master_key_id: 3, len: 4 }");
}
