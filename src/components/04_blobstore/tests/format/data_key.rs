//! The per-blob data key: random, redacted in `Debug`.

use sunnycloud_blobstore::{DATA_KEY_LEN, DataKey};

use crate::format::support::KEY_BYTES;

#[test]
fn a_generated_key_is_256_random_bits_and_differs_each_time() {
    let first = DataKey::generate().expect("generate");
    let second = DataKey::generate().expect("generate");

    assert_eq!(first.as_bytes().len(), DATA_KEY_LEN);
    assert_eq!(DATA_KEY_LEN, 32);
    assert_ne!(first.as_bytes(), second.as_bytes());
    assert_ne!(first.as_bytes(), &[0; DATA_KEY_LEN]);
}

#[test]
fn debug_prints_a_redaction_and_no_key_bytes() {
    let key = DataKey::from_bytes(&KEY_BYTES);

    let text = format!("{key:?} {key:#?}");

    assert!(text.contains("redacted"));
    assert!(!text.contains("42"));
    assert!(!text.contains("66"));
}
