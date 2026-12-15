//! IT-19-8 and the passphrase change: generations, the pin, and what a new passphrase keeps.

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn rewrap(
    vault: &UnlockedVault,
    header: &[u8],
    passphrase: &str,
    pin: Option<u64>,
) -> Result<RewrappedHeader, VaultError> {
    let params = KdfParams::default();
    rewrap_header_with(
        vault,
        header,
        passphrase,
        params,
        pin,
        &mut seeded(21),
        &mut quick,
    )
}

#[test]
fn a_new_passphrase_replaces_the_old_one_and_keeps_the_recovery_key() {
    // Arrange
    let new = create_quick(20);

    // Act
    let second = rewrap(&new.vault, &new.header_bytes, SECOND, None).expect("a valid change");
    let third = rewrap(&new.vault, &second.header_bytes, FIRST, None).expect("a valid change");

    // Assert
    assert_eq!((second.generation, third.generation), (2, 3));
    for (header, generation, opens, refused) in [
        (&new.header_bytes, 1, FIRST, SECOND),
        (&second.header_bytes, 2, SECOND, FIRST),
        (&third.header_bytes, 3, FIRST, SECOND),
    ] {
        let by_passphrase = unlock_quick(header, opens, None).expect("the current passphrase");
        let by_recovery = recover(header, &new.recovery_key).expect("the recovery key");
        let expected = (
            *new.vault.key.bytes(),
            new.vault.vault_id,
            generation,
            "Papers",
        );
        assert_eq!(identity(&by_passphrase), expected);
        assert_eq!(identity(&by_recovery), expected);
        assert_eq!(
            error(unlock_quick(header, refused, None)),
            Some(VaultError::WrongPassphraseOrTampered)
        );
    }
    let (first, third) = (&new.header_bytes[..], &third.header_bytes[..]);
    assert_ne!(first[37..53], third[37..53], "the salt is new each time");
}

#[test]
fn a_header_opens_only_at_or_above_the_pin() {
    // Arrange
    let new = create_quick(22);
    let second = rewrap(&new.vault, &new.header_bytes, FIRST, None).expect("a valid change");
    let third = rewrap(&new.vault, &second.header_bytes, FIRST, None).expect("a valid change");
    let headers = [new.header_bytes, second.header_bytes, third.header_bytes];

    for (header, seen) in headers.iter().zip(1u64..) {
        for pin in [None, Some(1), Some(2), Some(3)] {
            // Act
            let outcomes = [
                unlock_quick(header, FIRST, pin),
                unlock_with_recovery(header, &new.recovery_key, pin, Platform::Native),
            ];

            // Assert
            let expected = pin
                .filter(|pinned| seen < *pinned)
                .map(|pinned| VaultError::HeaderRolledBack { seen, pinned });
            assert_eq!(outcomes.map(error), [expected; 2], "{seen} {pin:?}");
        }
    }
}

#[test]
fn an_edited_generation_does_not_open() {
    // Arrange
    let new = create_quick(23);
    let second = rewrap(&new.vault, &new.header_bytes, FIRST, None).expect("a valid change");
    let edited = |header: &[u8], generation: u64| {
        let mut bytes = header.to_vec();
        bytes[1..9].copy_from_slice(&generation.to_be_bytes());
        bytes
    };

    // Act
    let outcomes = [
        unlock_quick(&edited(&new.header_bytes, 3), FIRST, None),
        unlock_quick(&edited(&second.header_bytes, 1), FIRST, None),
        recover(&edited(&new.header_bytes, u64::MAX), &new.recovery_key),
    ];

    // Assert
    assert_eq!(outcomes.map(error), [Some(VaultError::HeaderAuthFailed); 3]);
}

#[test]
fn a_change_needs_the_newest_genuine_header_of_the_same_vault() {
    // Arrange
    let new = create_quick(24);
    let other = create_quick(25);
    let second = rewrap(&new.vault, &new.header_bytes, FIRST, None).expect("a valid change");
    let reopened = unlock_quick(&second.header_bytes, FIRST, None).expect("generation 2");
    let mut tampered = new.header_bytes.clone();
    tampered[130] ^= 1;
    let mut last = UnverifiedHeader::read(&new.header_bytes, KDF_M_COST_NATIVE_CAP_KIB)
        .expect("a well-formed header")
        .header;
    last.generation = u64::MAX;
    let last = last.sealed_bytes(&new.vault.key);
    let rolled_back = |pinned| VaultError::HeaderRolledBack { seen: 1, pinned };

    // Act
    let outcomes = [
        rewrap(&new.vault, &other.header_bytes, SECOND, None),
        rewrap(&new.vault, &tampered, SECOND, None),
        // Older than the header the vault was opened with, and older than the caller's pin.
        rewrap(&reopened, &new.header_bytes, SECOND, None),
        rewrap(&new.vault, &new.header_bytes, SECOND, Some(5)),
        rewrap(&new.vault, &last, SECOND, None),
        rewrap(&new.vault, &new.header_bytes, "bluehousecar", None),
    ];

    // Assert
    assert_eq!(
        outcomes.map(error),
        [
            Some(VaultError::KeyCommitmentMismatch),
            Some(VaultError::HeaderAuthFailed),
            Some(rolled_back(2)),
            Some(rolled_back(5)),
            Some(VaultError::GenerationExhausted),
            Some(VaultError::TooWeak),
        ]
    );
}

#[test]
fn a_change_refuses_costs_that_not_every_client_can_open_and_derives_nothing() {
    // Arrange
    let new = create_quick(26);
    let cases = [
        ((65_535, 3, 1), ParamField::MCost),
        ((131_073, 3, 1), ParamField::MCost),
        ((65_536, 2, 1), ParamField::TCost),
        ((65_536, 11, 1), ParamField::TCost),
        ((65_536, 3, 2), ParamField::PCost),
    ];

    for ((m_cost_kib, t_cost, p_cost), field) in cases {
        let params = KdfParams {
            m_cost_kib,
            t_cost,
            p_cost,
        };
        let mut derivations = 0;
        let mut counting = |passphrase: &[u8], params: &KdfParams, salt: &[u8; 16]| {
            derivations += 1;
            quick(passphrase, params, salt)
        };

        // Act
        let outcome = rewrap_header_with(
            &new.vault,
            &new.header_bytes,
            SECOND,
            params,
            None,
            &mut seeded(27),
            &mut counting,
        );

        // Assert
        let refused = VaultError::ParamsOutOfBounds { field };
        assert_eq!((error(outcome), derivations), (Some(refused), 0));
    }
}
