use alloc::string::{String, ToString};
use alloc::vec::Vec;

use zeroize::Zeroizing;

use crate::constants::*;
use crate::secret::{Key, Mac, random};
use crate::{KnownVault, ParamField, RandomSource, UnlockedVault, VaultError};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[cfg(feature = "passphrase-policy")]
mod vectors;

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

/// 10,000 damaged forms of `genuine`, in this order: one bit flipped, at every place; cut at every length; longer by 1
/// byte up to twice as long; then 2 to 16 bytes written over, at random places.
pub(crate) fn damaged(genuine: &[u8], seed: u8) -> impl Iterator<Item = Vec<u8>> {
    let mut source = seeded(seed);
    let mut random = move |bytes: &mut [u8]| {
        source.fill(bytes).expect("the seeded source never fails");
    };
    let length = genuine.len();
    let changed = (0..).map(move |nth| {
        let mut bytes = genuine.to_vec();
        if nth < 8 * length {
            bytes[nth / 8] ^= 1 << (nth % 8);
        } else if nth < 9 * length {
            bytes.truncate(nth - 8 * length);
        } else if nth < 10 * length {
            bytes.resize(nth - 8 * length + 1, 0);
            random(&mut bytes[length..]);
        } else {
            let mut count = [0];
            random(&mut count);
            for _ in 0..2 + count[0] % 15 {
                let mut place = [0; 3];
                random(&mut place);
                bytes[usize::from(u16::from_be_bytes([place[0], place[1]])) % length] = place[2];
            }
        }
        bytes
    });
    changed.filter(move |bytes| bytes != genuine).take(10_000)
}

/// The errors of many damaged inputs as one number, so that a test names one constant for every platform.
pub(crate) struct Errors(blake3::Hasher);

impl Errors {
    pub(crate) fn new() -> Self {
        Self(blake3::Hasher::new())
    }

    pub(crate) fn add(&mut self, error: VaultError) {
        self.0.update(alloc::format!("{error:?};").as_bytes());
    }

    pub(crate) fn digest(&self) -> String {
        self.0.finalize().to_hex()[..16].to_string()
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
