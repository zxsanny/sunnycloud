//! AC-4: a wrapped data key is bound to its blob and to its master key id. One loaded keyring, one case after
//! the other: a wrap unwraps for its own blob and key id; a wrap of one blob does not unwrap as another; a key id
//! the ring does not hold is key unavailable; damaged or short wrapped bytes yield no key; every wrap uses a
//! fresh nonce; a keyring that was never verified wraps and unwraps nothing.

use contracts::BlobError;
use sunnycloud_blobstore::{DATA_KEY_LEN, DataKey};
use uuid::Uuid;

use crate::keyring::support::{Env, KEY_ONE};

#[tokio::test]
async fn a_wrap_is_bound_to_its_blob_and_key_id_and_damaged_wraps_a_foreign_ring_and_an_unverified_keyring_yield_no_key()
 {
    // Arrange
    let env = Env::new().await;
    let keyring = env.keyring_with_key(&KEY_ONE);
    keyring.load_and_verify().await.expect("start");
    let unverified = env.keyring_with_key(&KEY_ONE);
    let (b1, b2) = (Uuid::new_v4(), Uuid::new_v4());
    let key = DataKey::generate().expect("data key");
    let (wrapped, key_id) = keyring.wrap_data_key(b1, &key).expect("wrap");
    let mut damaged = vec![
        Vec::new(),
        wrapped[..wrapped.len() - 1].to_vec(),
        [wrapped.clone(), vec![0]].concat(),
    ];
    for at in [0, 30, wrapped.len() - 1] {
        let mut flipped = wrapped.clone();
        flipped[at] ^= 1;
        damaged.push(flipped);
    }

    // Act
    let opened = keyring.unwrap_data_key(b1, &wrapped, key_id);
    let as_b2 = keyring.unwrap_data_key(b2, &wrapped, key_id);
    let foreign_key_ids: Vec<_> = [2, 3, 0, -1, i16::MAX]
        .into_iter()
        .map(|id| keyring.unwrap_data_key(b1, &wrapped, id))
        .collect();
    let damaged_results: Vec<_> = damaged
        .iter()
        .map(|bytes| keyring.unwrap_data_key(b1, bytes, key_id))
        .collect();
    let second_wrap = keyring.wrap_data_key(b1, &key).expect("wrap");
    let unverified_wrap = unverified.wrap_data_key(Uuid::new_v4(), &key);
    let unverified_open = unverified.unwrap_data_key(Uuid::new_v4(), &[0; 72], 1);

    // Assert
    let own = "a wrap unwraps for its own blob and key id";
    assert_eq!(key_id, 1, "{own}");
    assert_eq!(opened.expect("unwrap").as_bytes(), key.as_bytes(), "{own}");
    assert_eq!(wrapped.len(), 24 + DATA_KEY_LEN + 16, "{own}");
    assert!(
        !wrapped.windows(DATA_KEY_LEN).any(|w| w == key.as_bytes()),
        "{own}"
    );
    assert!(
        matches!(as_b2, Err(BlobError::KeyUnavailable)),
        "a wrap of one blob does not unwrap as another"
    );
    assert!(
        foreign_key_ids
            .iter()
            .all(|r| matches!(r, Err(BlobError::KeyUnavailable))),
        "a key id the ring does not hold is key unavailable"
    );
    assert!(
        damaged_results
            .iter()
            .all(|r| matches!(r, Err(BlobError::KeyUnavailable))),
        "damaged or short wrapped bytes yield no key"
    );
    assert_ne!(wrapped, second_wrap.0, "every wrap uses a fresh nonce");
    assert!(
        matches!(unverified_wrap, Err(BlobError::KeyUnavailable)),
        "a keyring that was never verified wraps nothing"
    );
    assert!(
        matches!(unverified_open, Err(BlobError::KeyUnavailable)),
        "a keyring that was never verified unwraps nothing"
    );
    drop((keyring, unverified));
    env.finish().await;
}
