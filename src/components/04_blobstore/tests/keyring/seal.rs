//! AZ-4722 AC-2 (the 04 part): a small secret sealed under the master key opens only with the same AAD and key
//! id; it never opens as a blob's wrapped data key, nor a wrapped data key as a secret; damaged bytes, a key id the
//! ring does not hold and an unverified keyring open nothing.

use contracts::{BlobError, SealedSecret, SecretSealer};
use sunnycloud_blobstore::DataKey;
use uuid::Uuid;

use crate::keyring::support::{Env, KEY_ONE};

const TOKEN: &[u8] = b"1//refresh-token-LLLL2222";

#[tokio::test]
async fn a_sealed_secret_opens_only_with_its_aad_and_key_and_never_as_a_data_key() {
    // Arrange
    let env = Env::new().await;
    let keyring = env.keyring_with_key(&KEY_ONE);
    keyring.load_and_verify().await.expect("start");
    let unverified = env.keyring_with_key(&KEY_ONE);
    let account = Uuid::new_v4();
    let blob = Uuid::new_v4();
    let data_key = DataKey::generate().expect("data key");
    let (wrapped, wrap_key_id) = keyring.wrap_data_key(blob, &data_key).expect("wrap");
    let as_secret = SealedSecret {
        bytes: wrapped,
        master_key_id: wrap_key_id,
    };

    // Act
    let sealed = keyring.seal(account.as_bytes(), TOKEN).expect("seal");
    let opened = keyring.open(account.as_bytes(), &sealed);
    let other_aad = keyring.open(Uuid::new_v4().as_bytes(), &sealed);
    let foreign_id = keyring.open(
        account.as_bytes(),
        &SealedSecret {
            master_key_id: 9,
            ..sealed.clone()
        },
    );
    let mut flipped = sealed.clone();
    flipped.bytes[30] ^= 1;
    let damaged = keyring.open(account.as_bytes(), &flipped);
    let wrapped_key_as_secret = keyring.open(blob.as_bytes(), &as_secret);
    let key_sized = keyring
        .seal(blob.as_bytes(), data_key.as_bytes())
        .expect("seal");
    let secret_as_wrapped_key =
        keyring.unwrap_data_key(blob, &key_sized.bytes, key_sized.master_key_id);
    let unverified_seal = unverified.seal(account.as_bytes(), TOKEN);
    let unverified_open = unverified.open(account.as_bytes(), &sealed);

    // Assert
    assert_eq!(
        opened.expect("open").as_slice(),
        TOKEN,
        "a secret opens with its own aad"
    );
    assert_eq!(sealed.master_key_id, 1, "sealed under the current key");
    assert!(
        !sealed.bytes.windows(TOKEN.len()).any(|w| w == TOKEN),
        "the sealed bytes do not hold the plaintext"
    );
    for (case, result) in [
        ("another aad", other_aad),
        ("a key id the ring does not hold", foreign_id),
        ("damaged bytes", damaged),
        ("a wrapped data key", wrapped_key_as_secret),
        ("an unverified keyring", unverified_open),
    ] {
        assert!(
            matches!(result, Err(BlobError::KeyUnavailable)),
            "{case} opens nothing"
        );
    }
    assert!(
        matches!(secret_as_wrapped_key, Err(BlobError::KeyUnavailable)),
        "a sealed secret never unwraps as a data key"
    );
    assert!(
        matches!(unverified_seal, Err(BlobError::KeyUnavailable)),
        "an unverified keyring seals nothing"
    );
}
