//! IT-19-4 and IT-19-6: a header that differs in any byte, or that was put together from others, does not open.

use super::*;
use crate::header::VaultId;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const VAULT_ID: core::ops::Range<usize> = 9..25;
const PASSPHRASE_WRAP: core::ops::Range<usize> = 53..125;
const RECOVERY_WRAP: core::ops::Range<usize> = 125..197;

/// A header with other bytes, sealed again by someone who holds the vault key.
fn resealed(bytes: &[u8], key: &Key, change: impl FnOnce(&mut Header)) -> Vec<u8> {
    let mut header = UnverifiedHeader::read(bytes, KDF_M_COST_NATIVE_CAP_KIB)
        .expect("a well-formed header")
        .header;
    change(&mut header);
    header.sealed(key).0
}

#[test]
fn no_changed_byte_is_accepted_at_any_offset() {
    // Arrange
    let new = create_quick(10);
    let genuine = &new.header_bytes;
    let allowed = |offset: usize, error: VaultError| match error {
        VaultError::UnknownVersion => offset == 0,
        VaultError::ParamsOutOfBounds { .. } => (25..37).contains(&offset),
        VaultError::KeyCommitmentMismatch => (493..525).contains(&offset),
        VaultError::WrongPassphraseOrTampered => (9..197).contains(&offset),
        VaultError::HeaderAuthFailed => offset > 0,
        _ => false,
    };
    let mut tried = 0;

    for offset in 0..HEADER_LEN {
        let byte = genuine[offset];
        for value in [byte ^ 0x01, byte ^ 0xFF, 0x00] {
            if value == byte {
                continue;
            }
            let mut changed = genuine.clone();
            changed[offset] = value;

            // Act
            let outcomes = [
                unlock_quick(&changed, FIRST, None),
                recover(&changed, &new.recovery_key),
            ];

            // Assert
            for outcome in outcomes {
                let error = outcome.expect_err("a changed header opened");
                assert!(allowed(offset, error), "offset {offset}: {error:?}");
            }
            tried += 1;
        }
    }
    assert!(tried >= 2 * HEADER_LEN, "{tried}");
    assert!(unlock_quick(genuine, FIRST, None).is_ok());
}

#[test]
fn swapped_wraps_and_parts_of_another_generation_do_not_open() {
    // Arrange
    let new = create_quick(11);
    let next = rewrap_header_with(
        &new.vault,
        &new.header_bytes,
        SECOND,
        KdfParams::default(),
        None,
        &mut seeded(12),
        &mut quick,
    )
    .expect("a valid change")
    .header_bytes;
    let mut swapped = new.header_bytes.clone();
    swapped[PASSPHRASE_WRAP].copy_from_slice(&new.header_bytes[RECOVERY_WRAP]);
    swapped[RECOVERY_WRAP].copy_from_slice(&new.header_bytes[PASSPHRASE_WRAP]);
    // The old passphrase's costs, salt and wrap inside the new header.
    let mut revived = next.clone();
    revived[25..125].copy_from_slice(&new.header_bytes[25..125]);

    // Act
    let outcomes = [
        unlock_quick(&swapped, FIRST, None),
        recover(&swapped, &new.recovery_key),
        unlock_quick(&revived, FIRST, None),
        recover(&revived, &new.recovery_key),
    ];

    // Assert
    assert_eq!(
        outcomes.map(error),
        [
            Some(VaultError::WrongPassphraseOrTampered),
            Some(VaultError::WrongPassphraseOrTampered),
            Some(VaultError::HeaderAuthFailed),
            Some(VaultError::HeaderAuthFailed),
        ]
    );
}

/// AZ-4010 AC-2: headers made by someone who knows the passphrase and the recovery key, so every lock and the seal
/// are valid, but the key inside is not the one the commitment names.
#[test]
fn a_key_that_the_header_does_not_commit_to_is_refused() {
    // Arrange
    let new = create_quick(13);
    let other = create_quick(14);
    let genuine = &new.header_bytes;
    let id = new.vault.known.vault_id;
    let wrapping_key = recovery_wrapping_key(&from_text(&new.recovery_key).expect("its own text"));
    let foreign_in = |wrapping_key: &Key, id: &VaultId| {
        wrap_vault_key(wrapping_key, &[7; 24], id, &other.vault.key)
    };
    let header = UnverifiedHeader::read(genuine, KDF_M_COST_NATIVE_CAP_KIB)
        .expect("a well-formed header")
        .header;
    let passphrase_key =
        quick(FIRST.as_bytes(), &header.params, &header.salt).expect("the test derivation");

    let foreign_passphrase_wrap = resealed(genuine, &other.vault.key, |header| {
        header.passphrase_wrap = foreign_in(&passphrase_key, &id);
    });
    let foreign_recovery_wrap = resealed(genuine, &other.vault.key, |header| {
        header.recovery_wrap = foreign_in(&wrapping_key, &id);
    });
    // The same vault key under the id of another vault, with the old commitment.
    let relabelled = resealed(genuine, &new.vault.key, |header| {
        let id = other.vault.known.vault_id;
        header.vault_id = id;
        header.passphrase_wrap = wrap_vault_key(&passphrase_key, &[8; 24], &id, &new.vault.key);
        header.recovery_wrap = wrap_vault_key(&wrapping_key, &[9; 24], &id, &new.vault.key);
    });

    // Act
    let outcomes = [
        unlock_quick(&foreign_passphrase_wrap, FIRST, None),
        recover(&foreign_recovery_wrap, &new.recovery_key),
        unlock_quick(&relabelled, FIRST, None),
        recover(&relabelled, &new.recovery_key),
    ];
    // The other lock of a header with one foreign wrap holds the right key, but the seal is not from that key.
    let intact_side = [
        recover(&foreign_passphrase_wrap, &new.recovery_key),
        unlock_quick(&foreign_recovery_wrap, FIRST, None),
    ];

    // Assert
    assert_eq!(
        outcomes.map(error),
        [Some(VaultError::KeyCommitmentMismatch); 4]
    );
    assert_eq!(
        intact_side.map(error),
        [Some(VaultError::HeaderAuthFailed); 2]
    );
    assert!(unlock_quick(genuine, FIRST, None).is_ok());
}

/// A bare relabel, without the key: the locks are bound to the vault id.
#[test]
fn a_vault_id_of_another_vault_or_another_recovery_key_does_not_open() {
    // Arrange
    let (new, other) = (create_quick(15), create_quick(16));
    let mut relabelled = new.header_bytes.clone();
    relabelled[VAULT_ID].copy_from_slice(&other.vault.known.vault_id);

    // Act
    let outcomes = [
        unlock_quick(&relabelled, FIRST, None),
        recover(&relabelled, &new.recovery_key),
        recover(&new.header_bytes, &other.recovery_key),
    ];
    let mistyped = recover(&new.header_bytes, &new.recovery_key[1..]);

    // Assert
    assert_eq!(
        outcomes.map(error),
        [Some(VaultError::WrongPassphraseOrTampered); 3]
    );
    assert_eq!(error(mistyped), Some(VaultError::RecoveryKeyInvalid));
}

/// AZ-4010 AC-7: a server cannot lower the cost of a guess.
#[test]
fn weaker_costs_from_the_server_do_not_open() {
    // Arrange
    let strong = KdfParams {
        m_cost_kib: KDF_M_COST_SHARED_CAP_KIB,
        ..KdfParams::default()
    };
    let new = create_vault_with(FIRST, "", strong, &mut seeded(17), &mut quick)
        .expect("a valid passphrase");
    let mut weaker = new.header_bytes.clone();
    weaker[25..29].copy_from_slice(&KDF_M_COST_MIN_KIB.to_be_bytes());

    // Act
    let outcomes = [
        unlock_quick(&weaker, FIRST, None),
        recover(&weaker, &new.recovery_key),
    ];

    // Assert
    assert_eq!(
        outcomes.map(error),
        [
            Some(VaultError::WrongPassphraseOrTampered),
            Some(VaultError::HeaderAuthFailed),
        ]
    );
}

/// Only a holder of the vault key can write these; the reader still refuses them without a panic.
#[test]
fn a_sealed_name_that_breaks_its_own_rules_is_malformed() {
    // Arrange
    let new = create_quick(18);
    let key = &new.vault.key;
    let id = new.vault.known.vault_id;
    let name_key = key.derive("sunnycloud vault header name v1");
    let label = [&b"sunnycloud vault header name v1"[..], &id].concat();
    let header_with = |padded: [u8; 256]| {
        resealed(&new.header_bytes, key, |header| {
            header.name = crate::secret::seal(&name_key, &[3; 24], &label, &padded);
        })
    };
    let padded = |length: u8, text: &[u8]| {
        let mut bytes = [0; 256];
        bytes[0] = length;
        bytes[1..=text.len()].copy_from_slice(text);
        bytes
    };

    // Act
    let outcomes = [
        unlock_quick(&header_with(padded(2, b"abc")), FIRST, None),
        unlock_quick(&header_with(padded(2, &[0xC3, 0x28])), FIRST, None),
    ];
    let control = unlock_quick(&header_with(padded(3, b"abc")), FIRST, None);

    // Assert
    assert_eq!(outcomes.map(error), [Some(VaultError::HeaderMalformed); 2]);
    assert_eq!(control.expect("a well-formed name").name(), "abc");
}
