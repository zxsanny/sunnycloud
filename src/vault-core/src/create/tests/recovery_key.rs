//! A new recovery key for a vault (backlog `new-recovery-key-for-a-vault`): the new key opens the vault and the old
//! one no longer does, the passphrase and the vault key stay, and a device that has seen the new header refuses the
//! old one.

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn renew(
    vault: &UnlockedVault,
    header: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
) -> Result<NewRecoveryKey, VaultError> {
    new_recovery_key_with(
        vault,
        header,
        passphrase,
        known,
        &mut seeded(41),
        &mut quick,
    )
}

#[test]
fn the_new_recovery_key_opens_the_vault_and_the_old_one_no_longer_does() {
    // Arrange
    let new = create_quick(40);

    // Act
    let renewed = renew(&new.vault, &new.header_bytes, FIRST, None).expect("the passphrase");

    // Assert
    let header = &renewed.header_bytes;
    let expected = (*new.vault.key.bytes(), renewed.known, "Papers");
    let by_new = recover(header, &renewed.recovery_key).expect("the new recovery key");
    let by_passphrase = unlock_quick(header, FIRST, None).expect("the same passphrase");
    assert_eq!(identity(&by_new), expected);
    assert_eq!(identity(&by_passphrase), expected);
    assert_eq!(
        error(recover(header, &new.recovery_key)),
        Some(VaultError::WrongPassphraseOrTampered)
    );
    assert_ne!(*renewed.recovery_key, *new.recovery_key);
    assert_eq!(renewed.known.generation(), 2);
}

#[test]
fn a_device_that_saw_the_new_header_refuses_the_old_one_with_either_key() {
    // Arrange
    let new = create_quick(42);
    let renewed = renew(&new.vault, &new.header_bytes, FIRST, None).expect("the passphrase");

    // Act
    let outcomes = [
        error(unlock_with_recovery(
            &new.header_bytes,
            &new.recovery_key,
            Some(&renewed.known),
            Platform::Native,
        )),
        error(unlock_quick(&new.header_bytes, FIRST, Some(&renewed.known))),
    ];

    // Assert
    let rolled_back = Some(VaultError::HeaderRolledBack { seen: 1, pinned: 2 });
    assert_eq!(outcomes, [rolled_back; 2]);
}

#[test]
fn a_wrong_passphrase_or_an_older_header_changes_nothing() {
    // Arrange
    let new = create_quick(43);
    let second = renew(&new.vault, &new.header_bytes, FIRST, None).expect("the passphrase");
    let opened = unlock_quick(&second.header_bytes, FIRST, None).expect("the newest header");

    // Act
    let outcomes = [
        error(renew(&new.vault, &new.header_bytes, SECOND, None)),
        error(renew(&opened, &new.header_bytes, FIRST, None)),
        error(renew(
            &new.vault,
            &new.header_bytes,
            FIRST,
            Some(&second.known),
        )),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Some(VaultError::WrongPassphraseOrTampered),
            Some(VaultError::HeaderRolledBack { seen: 1, pinned: 2 }),
            Some(VaultError::HeaderRolledBack { seen: 1, pinned: 2 }),
        ]
    );
}

#[test]
fn the_passphrase_changes_after_a_new_recovery_key_and_both_keep_working() {
    // Arrange
    let new = create_quick(44);
    let renewed = renew(&new.vault, &new.header_bytes, FIRST, None).expect("the passphrase");

    // Act
    let changed = rewrap_header_with(
        &new.vault,
        &renewed.header_bytes,
        SECOND,
        KdfParams::default(),
        Some(&renewed.known),
        &mut seeded(45),
        &mut quick,
    )
    .expect("a valid change");

    // Assert
    let header = &changed.header_bytes;
    assert!(recover(header, &renewed.recovery_key).is_ok());
    assert!(unlock_quick(header, SECOND, None).is_ok());
    assert_eq!(changed.known.generation(), 3);
}
