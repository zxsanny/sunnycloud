use alloc::string::{String, ToString};
use alloc::vec::Vec;

use zeroize::Zeroizing;

use crate::constants::*;
use crate::secret::{Key, Mac, random};
use crate::{KnownVault, ParamField, RandomSource, UnlockedVault, VaultError};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Deterministic random bytes: BLAKE3 in keyed XOF mode.
pub(crate) struct Seeded(blake3::OutputReader);

impl RandomSource for Seeded {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        self.0.fill(dest);
        Ok(())
    }
}

pub(crate) fn seeded(seed: u8) -> Seeded {
    Seeded(blake3::Hasher::new_keyed(&[seed; 32]).finalize_xof())
}

pub(crate) fn vault(source: &mut Seeded) -> UnlockedVault {
    UnlockedVault {
        key: Key::random(source).expect("the seeded source never fails"),
        known: KnownVault {
            vault_id: random(source).expect("the seeded source never fails"),
            generation: 1,
            seal: [0; 32],
        },
        name: Zeroizing::new(String::new()),
    }
}

/// One value of every variant; the exhaustive match in `field_kinds` fails to compile when a variant is added.
fn every_variant() -> Vec<VaultError> {
    alloc::vec![
        VaultError::TooShort,
        VaultError::TooWeak,
        VaultError::Rng,
        VaultError::ParamsOutOfBounds {
            field: ParamField::TCost,
        },
        VaultError::HeaderMalformed,
        VaultError::UnknownVersion,
        VaultError::HeaderAuthFailed,
        VaultError::WrongPassphraseOrTampered,
        VaultError::KeyCommitmentMismatch,
        VaultError::HeaderRolledBack { seen: 1, pinned: 2 },
        VaultError::RecoveryKeyInvalid,
        VaultError::TooLarge {
            limit: DEFAULT_MAX_FILE_BYTES,
        },
        VaultError::ChunkSize,
        VaultError::LengthMismatch,
        VaultError::WrappedKeyRejected,
        VaultError::ChunkAuthFailed { index: 7 },
        VaultError::Truncated,
        VaultError::TrailingData,
        VaultError::NameRejected,
        VaultError::NotTheKnownVault,
        VaultError::Closed,
        VaultError::GenerationExhausted,
        VaultError::OutOfMemory,
    ]
}

#[derive(Debug, PartialEq)]
enum FieldKind {
    None,
    BoundField,
    Counter,
}

/// Binds every field with its declared type, so a secret-typed field (key, passphrase, header bytes) cannot be
/// added to a variant without changing this function.
fn field_kinds(error: &VaultError) -> Vec<FieldKind> {
    fn counter(_: &u64) -> FieldKind {
        FieldKind::Counter
    }
    fn index(_: &u32) -> FieldKind {
        FieldKind::Counter
    }
    fn bound(_: &ParamField) -> FieldKind {
        FieldKind::BoundField
    }
    match error {
        VaultError::ParamsOutOfBounds { field } => alloc::vec![bound(field)],
        VaultError::HeaderRolledBack { seen, pinned } => {
            alloc::vec![counter(seen), counter(pinned)]
        }
        VaultError::TooLarge { limit } => alloc::vec![counter(limit)],
        VaultError::ChunkAuthFailed { index: chunk } => alloc::vec![index(chunk)],
        VaultError::TooShort
        | VaultError::TooWeak
        | VaultError::Rng
        | VaultError::HeaderMalformed
        | VaultError::UnknownVersion
        | VaultError::HeaderAuthFailed
        | VaultError::WrongPassphraseOrTampered
        | VaultError::KeyCommitmentMismatch
        | VaultError::RecoveryKeyInvalid
        | VaultError::ChunkSize
        | VaultError::LengthMismatch
        | VaultError::WrappedKeyRejected
        | VaultError::Truncated
        | VaultError::TrailingData
        | VaultError::NameRejected
        | VaultError::NotTheKnownVault
        | VaultError::Closed
        | VaultError::GenerationExhausted
        | VaultError::OutOfMemory => alloc::vec![FieldKind::None],
    }
}

#[test]
fn no_variant_carries_a_secret_typed_field() {
    // Arrange
    let variants = every_variant();

    // Act
    let carried: Vec<FieldKind> = variants
        .iter()
        .flat_map(field_kinds)
        .filter(|kind| *kind != FieldKind::None)
        .collect();

    // Assert
    assert_eq!(
        carried,
        alloc::vec![
            FieldKind::BoundField,
            FieldKind::Counter,
            FieldKind::Counter,
            FieldKind::Counter,
            FieldKind::Counter,
        ]
    );
}

#[test]
fn display_names_only_non_secret_fields() {
    // Arrange
    let rolled_back = VaultError::HeaderRolledBack { seen: 1, pinned: 2 };
    let bound = VaultError::ParamsOutOfBounds {
        field: ParamField::MCost,
    };
    let too_large = VaultError::TooLarge {
        limit: DEFAULT_MAX_FILE_BYTES,
    };

    // Act
    let texts = [
        rolled_back.to_string(),
        bound.to_string(),
        too_large.to_string(),
    ];

    // Assert
    assert_eq!(
        texts[0],
        "header generation 1 is older than the known generation 2"
    );
    assert_eq!(texts[1], "parameter m_cost is out of bounds");
    assert_eq!(texts[2], "size exceeds the limit of 104857600 bytes");
}

/// Does not compile when `$type` implements `$trait`: the call would then fit both implementations.
macro_rules! assert_lacks {
    ($($type:ty: $trait:path),+ $(,)?) => {$(
        const _: () = {
            struct Implemented;
            trait Ambiguous<A> {
                const CHECK: () = ();
            }
            impl<T: ?Sized> Ambiguous<()> for T {}
            impl<T: ?Sized + $trait> Ambiguous<Implemented> for T {}
            <$type as Ambiguous<_>>::CHECK
        };
    )+};
}

// AZ-4012 AC-1 and AC-2: what holds a key cannot be copied, and prints itself only where that shows no key.
assert_lacks!(
    Key: Clone,
    Key: core::fmt::Debug,
    crate::UnlockedVault: Clone,
    crate::FileEncryptor: Clone,
    crate::FileEncryptor: core::fmt::Debug,
    crate::FileDecryptor: Clone,
    crate::FileDecryptor: core::fmt::Debug,
);

// AC-4: secrets have no `==`, whose time depends on the first byte that differs. `Mac::matches` compares them.
assert_lacks!(
    Key: PartialEq,
    Mac: PartialEq,
    Mac: PartialEq<[u8; 32]>,
);
