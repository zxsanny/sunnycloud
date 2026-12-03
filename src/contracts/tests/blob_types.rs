//! AC-6: the `Debug` of a `BlobRef` never prints the wrapped key.

use contracts::BlobRef;
use uuid::Uuid;

#[test]
fn blob_ref_debug_hides_the_wrapped_key() {
    let blob = BlobRef {
        blob_id: Uuid::from_u128(1),
        size: 10,
        wrapped_key: vec![222, 173, 190, 239],
        master_key_id: 3,
    };

    let printed = format!("{blob:?}");

    assert!(printed.contains("<redacted>"), "{printed}");
    assert!(!printed.contains("222"), "{printed}");
    assert!(printed.contains("master_key_id: 3"), "{printed}");
}
