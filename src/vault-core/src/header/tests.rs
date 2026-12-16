//! IT-19-5 and the structural part of IT-19-4: what is refused before any key derivation. The headers are built by
//! the offsets of `vault_format.md`, not by the crate's writer.

use alloc::vec::Vec;

use crate::constants::*;
use crate::kdf::{KdfParams, Platform};
use crate::secret::Key;
use crate::unlock::unlock_with;
use crate::{KnownVault, ParamField, VaultError};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const GENERATION: usize = 1;
const COSTS: usize = 25;

fn header(m_cost: u32, t_cost: u32, p_cost: u32) -> Vec<u8> {
    let mut bytes = alloc::vec![0u8; 557];
    bytes[0] = 1;
    bytes[GENERATION..GENERATION + 8].copy_from_slice(&1u64.to_be_bytes());
    for (place, cost) in [m_cost, t_cost, p_cost].into_iter().enumerate() {
        bytes[COSTS + 4 * place..][..4].copy_from_slice(&cost.to_be_bytes());
    }
    bytes
}

/// Opens `bytes` with a derivation that only counts: the error and how often a key would have been derived.
fn opened(bytes: &[u8], known: Option<&KnownVault>, platform: Platform) -> (VaultError, usize) {
    let mut derivations = 0;
    let mut kdf = |_: &[u8], _: &KdfParams, _: &[u8; 16]| {
        derivations += 1;
        Ok(Key::zeroed())
    };
    let error = unlock_with(bytes, "any passphrase", known, platform, &mut kdf)
        .expect_err("a header without a real key must not open");
    (error, derivations)
}

const DERIVED: (VaultError, usize) = (VaultError::WrongPassphraseOrTampered, 1);

fn out_of_bounds(field: ParamField) -> (VaultError, usize) {
    (VaultError::ParamsOutOfBounds { field }, 0)
}

#[test]
fn costs_outside_the_bounds_name_their_field_and_derive_nothing() {
    // Arrange
    let mib = 1024;
    let cases = [0, 63 * mib, 64 * mib - 1, 513 * mib, 65_536 * mib, u32::MAX]
        .map(|m| (header(m, 3, 1), ParamField::MCost))
        .into_iter()
        .chain([0, 1, 2, 11, 255, u32::MAX].map(|t| (header(64 * mib, t, 1), ParamField::TCost)))
        .chain([0, 2, 4, u32::MAX].map(|p| (header(64 * mib, 3, p), ParamField::PCost)));

    for (bytes, field) in cases {
        for platform in [Platform::Native, Platform::WebOrMobile] {
            // Act
            let outcome = opened(&bytes, None, platform);

            // Assert
            assert_eq!(
                outcome,
                out_of_bounds(field),
                "{:?} {platform:?}",
                &bytes[25..37]
            );
        }
    }
}

#[test]
fn the_memory_cap_follows_the_platform() {
    // Arrange: memory in KiB, result natively, result in a browser or on a phone.
    let refused = out_of_bounds(ParamField::MCost);
    let cases = [
        (65_536, DERIVED, DERIVED),
        (131_072, DERIVED, DERIVED),
        (131_073, DERIVED, refused),
        (524_288, DERIVED, refused),
        (524_289, refused, refused),
    ];

    for (m_cost, native, shared) in cases {
        for t_cost in [3, 10] {
            let bytes = header(m_cost, t_cost, 1);

            // Act
            let outcomes = (
                opened(&bytes, None, Platform::Native),
                opened(&bytes, None, Platform::WebOrMobile),
            );

            // Assert
            assert_eq!(outcomes, (native, shared), "m {m_cost} t {t_cost}");
        }
    }
}

#[test]
fn unknown_versions_and_wrong_lengths_are_refused_before_the_costs() {
    // Arrange: costs far out of bounds, so a bounds check that ran first would show.
    let whole = header(u32::MAX, 0, 0);
    let version = |byte: u8| {
        let mut bytes = whole.clone();
        bytes[0] = byte;
        bytes
    };
    let longer = [&whole[..], &[0]].concat();
    let cases = [
        (Vec::new(), VaultError::HeaderMalformed),
        (alloc::vec![1], VaultError::HeaderMalformed),
        (
            whole[..HEADER_LEN - 1].to_vec(),
            VaultError::HeaderMalformed,
        ),
        (longer, VaultError::HeaderMalformed),
        (version(0), VaultError::UnknownVersion),
        (version(FORMAT_VERSION + 1), VaultError::UnknownVersion),
        (version(0xFF), VaultError::UnknownVersion),
        (alloc::vec![2], VaultError::UnknownVersion),
    ];

    for (bytes, expected) in cases {
        // Act
        let outcome = opened(&bytes, None, Platform::Native);

        // Assert
        assert_eq!(outcome, (expected, 0), "{} bytes", bytes.len());
    }
}

#[test]
fn an_older_header_than_the_known_one_is_refused_before_the_derivation() {
    // Arrange: the header has generation 1.
    let bytes = header(65_536, 3, 1);

    // Act
    let outcomes = [0, 1, 2].map(|generation| {
        let known = KnownVault {
            vault_id: [0; 16],
            generation,
            seal: [0; 32],
        };
        opened(&bytes, Some(&known), Platform::Native)
    });

    // Assert
    let rolled_back = VaultError::HeaderRolledBack { seen: 1, pinned: 2 };
    assert_eq!(outcomes, [DERIVED, DERIVED, (rolled_back, 0)]);
}
