//! IT-19-8, the passphrase change, and what a device remembers of a vault (owner decision D53).

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn rewrap(
    vault: &UnlockedVault,
    header: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
) -> Result<RewrappedHeader, VaultError> {
    let params = KdfParams::default();
    rewrap_header_with(
        vault,
        header,
        passphrase,
        params,
        known,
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
    assert_eq!(
        [second.known, third.known].map(|known| known.generation()),
        [2, 3]
    );
    for (header, known, opens, refused) in [
        (&new.header_bytes, new.vault.known(), FIRST, SECOND),
        (&second.header_bytes, second.known, SECOND, FIRST),
        (&third.header_bytes, third.known, FIRST, SECOND),
    ] {
        let by_passphrase = unlock_quick(header, opens, None).expect("the current passphrase");
        let by_recovery = recover(header, &new.recovery_key).expect("the recovery key");
        let expected = (*new.vault.key.bytes(), known, "Papers");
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
fn a_device_opens_the_header_it_knows_or_a_newer_one() {
    // Arrange
    let new = create_quick(22);
    let second = rewrap(&new.vault, &new.header_bytes, FIRST, None).expect("a valid change");
    let third = rewrap(&new.vault, &second.header_bytes, FIRST, None).expect("a valid change");
    let remembered = [new.vault.known(), second.known, third.known];
    let headers = [new.header_bytes, second.header_bytes, third.header_bytes];

    for (header, seen) in headers.iter().zip(1u64..) {
        for (known, pinned) in remembered.iter().zip(1u64..) {
            // Act
            let outcomes = [
                unlock_quick(header, FIRST, Some(known)),
                unlock_with_recovery(header, &new.recovery_key, Some(known), Platform::Native),
            ];

            // Assert
            let expected = (seen < pinned).then_some(VaultError::HeaderRolledBack { seen, pinned });
            assert_eq!(outcomes.map(error), [expected; 2], "{seen} {pinned}");
        }
    }
}

#[test]
fn another_vault_and_a_second_header_of_the_same_age_are_refused_before_the_derivation() {
    // Arrange: another vault of the same person with the same passphrase, and two answers to one passphrase change.
    let new = create_quick(28);
    let other = create_quick(29);
    let second = rewrap(&new.vault, &new.header_bytes, FIRST, None).expect("a valid change");
    let twin = rewrap_header_with(
        &new.vault,
        &new.header_bytes,
        FIRST,
        KdfParams::default(),
        None,
        &mut seeded(30),
        &mut quick,
    )
    .expect("a valid change");
    let mut derivations = 0;
    let mut open = |header: &[u8], known: Option<&KnownVault>| {
        let mut counting = |passphrase: &[u8], params: &KdfParams, salt: &[u8; 16]| {
            derivations += 1;
            quick(passphrase, params, salt)
        };
        error(unlock_with(
            header,
            FIRST,
            known,
            Platform::Native,
            &mut counting,
        ))
    };

    // Act
    let refused = [
        open(&other.header_bytes, Some(&new.vault.known())),
        open(&twin.header_bytes, Some(&second.known)),
    ];
    let forgotten = [
        open(&other.header_bytes, None),
        open(&twin.header_bytes, None),
    ];
    let changes = [
        rewrap(&new.vault, &other.header_bytes, SECOND, None),
        rewrap(&new.vault, &twin.header_bytes, SECOND, Some(&second.known)),
    ];

    // Assert
    let expected = [Some(VaultError::NotTheKnownVault); 2];
    assert_eq!(refused, expected);
    assert_eq!(forgotten, [None; 2], "a device without a memory opens both");
    assert_eq!(derivations, 2, "a refused header costs no derivation");
    assert_eq!(changes.map(error), expected);
}

#[test]
fn what_a_device_remembers_comes_back_from_its_bytes() {
    // Arrange
    let known = create_quick(31).vault.known();
    let bytes = known.to_bytes();

    // Act
    let same = KnownVault::from_bytes(&bytes);
    let damaged = [&bytes[..0], &bytes[..55], &[&bytes[..], &[0]].concat()]
        .map(|bytes| error(KnownVault::from_bytes(bytes)));

    // Assert: id, counter and seal, in this order (`vault_format.md`).
    assert_eq!(same, Ok(known));
    assert_eq!(bytes[16..24], 1u64.to_be_bytes());
    assert_eq!(damaged, [Some(VaultError::NotTheKnownVault); 3]);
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
    let last = last.sealed(&new.vault.key).0;
    let rolled_back = VaultError::HeaderRolledBack { seen: 1, pinned: 2 };

    // Act
    let outcomes = [
        rewrap(&new.vault, &other.header_bytes, SECOND, None),
        rewrap(&new.vault, &tampered, SECOND, None),
        // Older than the header the vault was opened with, and older than the one the device knows.
        rewrap(&reopened, &new.header_bytes, SECOND, None),
        rewrap(&new.vault, &new.header_bytes, SECOND, Some(&second.known)),
        rewrap(&new.vault, &last, SECOND, None),
        rewrap(&new.vault, &new.header_bytes, "bluehousecar", None),
    ];

    // Assert
    assert_eq!(
        outcomes.map(error),
        [
            Some(VaultError::NotTheKnownVault),
            Some(VaultError::HeaderAuthFailed),
            Some(rolled_back),
            Some(rolled_back),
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
