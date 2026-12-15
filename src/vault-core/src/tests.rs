use alloc::string::ToString;
use alloc::vec::Vec;

use crate::constants::*;
use crate::{ParamField, VaultError};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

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
        VaultError::Reordered,
        VaultError::TrailingData,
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
        | VaultError::Reordered
        | VaultError::TrailingData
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
        "header generation 1 is older than the pinned generation 2"
    );
    assert_eq!(texts[1], "parameter m_cost is out of bounds");
    assert_eq!(texts[2], "size exceeds the limit of 104857600 bytes");
}
