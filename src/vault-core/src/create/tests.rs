//! `create_vault`, `unlock`, `unlock_with_recovery` and `rewrap_header` together. Argon2id itself runs in
//! [`a_vault_opens_with_its_passphrase_and_its_recovery_key`] and `tests/header_bounds.rs`; the tables use a quick
//! derivation, because what they check does not depend on it.

use alloc::format;

use super::*;
use crate::constants::*;
use crate::kdf::Platform;
use crate::secret::KEY_LEN;
use crate::unlock::{unlock, unlock_with, unlock_with_recovery};
use crate::{ParamField, check_passphrase};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod known_header;
mod rewrap;
mod tamper;

const FIRST: &str = "qZ7!vR2#pL9@";
const SECOND: &str = "wK4$nT8&xB1%";

/// Deterministic random bytes: BLAKE3 in keyed XOF mode; fails when its budget of calls is used up.
struct Seeded {
    stream: blake3::OutputReader,
    calls_left: usize,
}

fn seeded(seed: u8) -> Seeded {
    Seeded {
        stream: blake3::Hasher::new_keyed(&[seed; 32]).finalize_xof(),
        calls_left: usize::MAX,
    }
}

impl RandomSource for Seeded {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        self.calls_left = self.calls_left.checked_sub(1).ok_or(VaultError::Rng)?;
        self.stream.fill(dest);
        Ok(())
    }
}

/// Test-only derivation: another passphrase, salt or cost gives another key, without Argon2id's time.
fn quick(passphrase: &[u8], params: &KdfParams, salt: &[u8; 16]) -> Result<Key, VaultError> {
    let mut hasher = blake3::Hasher::new_derive_key("test-only passphrase key");
    for cost in [params.m_cost_kib, params.t_cost, params.p_cost] {
        hasher.update(&cost.to_be_bytes());
    }
    hasher.update(salt).update(passphrase);
    let mut key = Key::zeroed();
    *key.bytes_mut() = *hasher.finalize().as_bytes();
    Ok(key)
}

fn create_quick(seed: u8) -> NewVault {
    let params = KdfParams::default();
    create_vault_with(FIRST, "Papers", params, &mut seeded(seed), &mut quick)
        .expect("a valid passphrase and name")
}

fn unlock_quick(
    header: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
) -> Result<UnlockedVault, VaultError> {
    unlock_with(header, passphrase, known, Platform::Native, &mut quick)
}

fn recover(header: &[u8], recovery_key: &str) -> Result<UnlockedVault, VaultError> {
    unlock_with_recovery(header, recovery_key, None, Platform::Native)
}

/// What tells two open vaults apart.
fn identity(vault: &UnlockedVault) -> ([u8; KEY_LEN], KnownVault, &str) {
    (*vault.key.bytes(), vault.known(), vault.name())
}

fn error<T>(outcome: Result<T, VaultError>) -> Option<VaultError> {
    outcome.err()
}

#[test]
fn a_vault_opens_with_its_passphrase_and_its_recovery_key() {
    // Arrange: the real Argon2id at the default costs; a passphrase with a letter that has two byte forms.
    let typed = "gr\u{0439} qZ7!vR2#pL9";
    let elsewhere = "\u{00A0}gr\u{0438}\u{0306} qZ7!vR2#pL9 ";
    let params = KdfParams::default();

    // Act
    let new = create_vault(typed, "Папери", params, &mut seeded(1)).expect("a valid passphrase");
    let header = &new.header_bytes;
    let same = unlock(
        header,
        typed,
        Some(&new.vault.known()),
        Platform::WebOrMobile,
    )
    .expect("the same text");
    let other = unlock(header, elsewhere, None, Platform::Native).expect("the other byte form");
    let recovered = recover(header, &new.recovery_key).expect("the recovery key");
    let wrong = unlock(header, FIRST, None, Platform::Native);

    // Assert
    assert_eq!(header.len(), HEADER_LEN);
    assert_eq!(
        (new.vault.known().generation(), new.vault.name()),
        (1, "Папери")
    );
    for opened in [&same, &other, &recovered] {
        assert_eq!(identity(opened), identity(&new.vault));
    }
    assert_eq!(error(wrong), Some(VaultError::WrongPassphraseOrTampered));
}

#[test]
fn refused_input_makes_no_vault_and_derives_nothing() {
    // Arrange
    let costs = |m_cost_kib, t_cost, p_cost| KdfParams {
        m_cost_kib,
        t_cost,
        p_cost,
    };
    let bounds = |field| VaultError::ParamsOutOfBounds { field };
    let fine = KdfParams::default();
    let long_name = "n".repeat(VAULT_NAME_MAX_BYTES + 1);
    let cases = [
        ("Xk9#mQ2$vL7", "", fine, VaultError::TooShort),
        // 12 characters as typed, 11 once the space at the end is gone.
        ("Xk9#mQ2$vL7 ", "", fine, VaultError::TooShort),
        ("bluehousecar", "", fine, VaultError::TooWeak),
        (FIRST, &long_name, fine, VaultError::TooLarge { limit: 255 }),
        (FIRST, "", costs(65_535, 3, 1), bounds(ParamField::MCost)),
        (FIRST, "", costs(131_073, 3, 1), bounds(ParamField::MCost)),
        (FIRST, "", costs(65_536, 2, 1), bounds(ParamField::TCost)),
        (FIRST, "", costs(65_536, 11, 1), bounds(ParamField::TCost)),
        (FIRST, "", costs(65_536, 3, 2), bounds(ParamField::PCost)),
    ];

    for (passphrase, name, params, expected) in cases {
        let mut derivations = 0;
        let mut counting = |passphrase: &[u8], params: &KdfParams, salt: &[u8; 16]| {
            derivations += 1;
            quick(passphrase, params, salt)
        };

        // Act
        let outcome = create_vault_with(passphrase, name, params, &mut seeded(2), &mut counting);

        // Assert
        assert_eq!(
            (error(outcome), derivations),
            (Some(expected), 0),
            "{expected:?}"
        );
    }
}

#[test]
fn the_shared_memory_cap_and_the_longest_name_are_accepted() {
    // Arrange
    let params = KdfParams {
        m_cost_kib: KDF_M_COST_SHARED_CAP_KIB,
        t_cost: KDF_T_COST_MAX,
        ..KdfParams::default()
    };
    let name = "n".repeat(VAULT_NAME_MAX_BYTES);

    // Act
    let new = create_vault_with(FIRST, &name, params, &mut seeded(3), &mut quick);
    let header = new.expect("values at their limits").header_bytes;
    let opened = unlock_with(&header, FIRST, None, Platform::WebOrMobile, &mut quick);

    // Assert
    assert_eq!(opened.expect("the same passphrase").name(), name);
}

#[test]
fn a_random_source_that_fails_at_any_point_makes_no_vault_and_no_header() {
    // Arrange: 7 random values in `create_vault`, 2 in `rewrap_header`.
    let failing = |calls_left| Seeded {
        calls_left,
        ..seeded(4)
    };
    let params = KdfParams::default();
    let made = create_quick(4);

    // Act
    let creations: alloc::vec::Vec<_> = (0..=7)
        .map(|calls| {
            error(create_vault_with(
                FIRST,
                "",
                params,
                &mut failing(calls),
                &mut quick,
            ))
        })
        .collect();
    let changes: alloc::vec::Vec<_> = (0..=2)
        .map(|calls| {
            error(rewrap_header_with(
                &made.vault,
                &made.header_bytes,
                SECOND,
                params,
                None,
                &mut failing(calls),
                &mut quick,
            ))
        })
        .collect();

    // Assert
    let (failure, success) = (Some(VaultError::Rng), None);
    assert_eq!(creations[..7], [failure; 7]);
    assert_eq!(creations[7], success);
    assert_eq!(changes, [failure, failure, success]);
}

/// AZ-4010 AC-6, last part: the recovery key and the vault key are nowhere but in the returned values.
#[test]
fn no_key_appears_in_the_header_or_in_debug_output() {
    // Arrange
    let new = create_quick(5);
    let recovery_key = from_text(&new.recovery_key).expect("its own text");
    let secrets = [*recovery_key.bytes(), *new.vault.key.bytes()];

    // Act
    let debug = format!("{new:?} {:?}", new.vault);

    // Assert
    for secret in secrets {
        assert!(
            !new.header_bytes
                .windows(8)
                .any(|window| secret.windows(8).any(|part| part == window))
        );
        let printed = format!("{:?}", &secret[..4]);
        assert!(!debug.contains(printed.trim_matches(['[', ']'])));
    }
    assert!(!debug.contains(&new.recovery_key[..9]));
    assert!(!debug.contains("Papers"), "{debug}");
}

/// The two entry points of the passphrase rule agree on the text they judge.
#[test]
fn the_passphrase_check_judges_the_prepared_text() {
    // Arrange: 11 characters in composed form, 12 as typed.
    let typed = "X\u{0438}\u{0306}9#mQ2$vL7";

    // Act
    let verdict = check_passphrase(typed);

    // Assert
    assert_eq!(typed.chars().count(), 12);
    assert_eq!(verdict, Err(VaultError::TooShort));
}
