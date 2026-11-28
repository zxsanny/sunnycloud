use alloc::string::ToString;
use alloc::vec::Vec;

use crate::constants::*;
use crate::{ParamField, RandomSource, VaultError};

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
        | VaultError::TrailingData => alloc::vec![FieldKind::None],
    }
}

#[test]
fn error_set_has_the_19_contract_variants_with_distinct_names() {
    // Arrange
    let variants = every_variant();

    // Act
    let mut names: Vec<&str> = variants.iter().map(VaultError::name).collect();
    names.sort_unstable();
    names.dedup();

    // Assert
    assert_eq!(names.len(), 19);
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
    assert_eq!(texts[2], "file exceeds the limit of 104857600 bytes");
}

#[test]
fn format_and_bound_constants_match_the_contract() {
    // Arrange
    let mib_in_kib = 1024u32;

    // Act
    let kdf = (
        KDF_M_COST_MIN_KIB / mib_in_kib,
        KDF_M_COST_NATIVE_CAP_KIB / mib_in_kib,
        KDF_T_COST_MIN,
        KDF_T_COST_MAX,
        KDF_P_COST,
    );
    let defaults = (
        DEFAULT_KDF_M_COST_KIB,
        DEFAULT_KDF_T_COST,
        DEFAULT_KDF_P_COST,
    );

    // Assert
    assert_eq!(FORMAT_VERSION, 1);
    assert_eq!(kdf, (64, 512, 3, 10, 1));
    assert_eq!(defaults, (65_536, 3, 1));
    assert_eq!((CHUNK_SIZE_MIN, CHUNK_SIZE_MAX), (65_536, 4_194_304));
    assert_eq!(DEFAULT_MAX_FILE_BYTES, 100 * 1024 * 1024);
}

struct FailingSource;

impl RandomSource for FailingSource {
    fn fill(&mut self, _dest: &mut [u8]) -> Result<(), VaultError> {
        Err(VaultError::Rng)
    }
}

struct CountingSource(u8);

impl RandomSource for CountingSource {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest.iter_mut() {
            *byte = self.0;
            self.0 = self.0.wrapping_add(1);
        }
        Ok(())
    }
}

fn draw(source: &mut dyn RandomSource, len: usize) -> Result<Vec<u8>, VaultError> {
    let mut buffer = alloc::vec![0u8; len];
    source.fill(&mut buffer)?;
    Ok(buffer)
}

#[test]
fn injected_source_is_usable_as_a_trait_object() {
    // Arrange
    let mut deterministic = CountingSource(5);
    let mut failing = FailingSource;

    // Act
    let drawn = draw(&mut deterministic, 3);
    let failed = draw(&mut failing, 3);

    // Assert
    assert_eq!(drawn, Ok(alloc::vec![5, 6, 7]));
    assert_eq!(failed, Err(VaultError::Rng));
}

/// Variant names and field counts of the `VaultError` line of the contract, e.g. `HeaderRolledBack{seen, pinned}`.
#[cfg(not(target_arch = "wasm32"))]
fn contract_variants(contract: &str) -> Vec<(alloc::string::String, usize)> {
    let line = contract
        .lines()
        .find(|line| line.starts_with("`VaultError` (complete set"))
        .unwrap_or("");
    line.split('`')
        .skip(1)
        .step_by(2)
        .skip(1)
        .map(|token| match token.split_once('{') {
            Some((name, fields)) => (name.to_string(), fields.split(',').count()),
            None => (token.to_string(), 0),
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn error_set_matches_the_contract_file() {
    // Arrange
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../_docs/02_document/contracts/19_vault_core/vault_core_api.md"
    );
    let contract = std::fs::read_to_string(path).expect("vault_core_api.md is readable");

    // Act
    let expected = contract_variants(&contract);
    let actual: Vec<(alloc::string::String, usize)> = every_variant()
        .iter()
        .map(|error| {
            let fields = field_kinds(error)
                .into_iter()
                .filter(|kind| *kind != FieldKind::None)
                .count();
            (error.name().to_string(), fields)
        })
        .collect();

    // Assert
    assert_eq!(actual, expected);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn contract_parser_reports_a_missing_variant() {
    // Arrange
    let seeded = "`VaultError` (complete set for 1.0.0): `TooShort`, `HeaderRolledBack{seen, pinned}`, plus text";

    // Act
    let parsed = contract_variants(seeded);

    // Assert
    assert_eq!(
        parsed,
        alloc::vec![
            ("TooShort".to_string(), 0),
            ("HeaderRolledBack".to_string(), 2)
        ]
    );
}

/// The table row of a contract file whose first cell is `first_cell`, e.g. "`t_cost`"; empty when absent.
#[cfg(not(target_arch = "wasm32"))]
fn contract_row<'a>(contract: &'a str, first_cell: &str) -> &'a str {
    let prefix = alloc::format!("| {first_cell} |");
    contract
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or("")
}

/// `65536` as the contract files write it: `65,536`.
#[cfg(not(target_arch = "wasm32"))]
fn grouped(value: u64) -> alloc::string::String {
    let digits = value.to_string();
    let mut text = alloc::string::String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Every value of `constants` as the contract files state it, as `(file, row, text)`; returns the statements the
/// named row does not contain, so a changed constant or a changed contract value fails the comparison.
#[cfg(not(target_arch = "wasm32"))]
fn unstated_constants(api: &str, format: &str) -> Vec<alloc::string::String> {
    const KIB: u32 = 1024;
    const MIB: u32 = 1024 * 1024;
    let statements = [
        (
            api,
            "`KdfParams`",
            alloc::format!(
                "default {} KiB ({} MiB), t = {DEFAULT_KDF_T_COST}, p = {DEFAULT_KDF_P_COST}",
                grouped(u64::from(DEFAULT_KDF_M_COST_KIB)),
                DEFAULT_KDF_M_COST_KIB / KIB
            ),
        ),
        (
            api,
            "`max_file_bytes`",
            alloc::format!("default {} bytes", grouped(DEFAULT_MAX_FILE_BYTES)),
        ),
        (
            api,
            "`check_passphrase`",
            alloc::format!(
                "`TooShort` (< {PASSPHRASE_MIN_CHARS} characters: Unicode scalar values, input as given (no normalisation; open point 3))"
            ),
        ),
        (
            api,
            "`check_passphrase`",
            alloc::format!("`TooWeak` (zxcvbn score < {PASSPHRASE_MIN_ZXCVBN_SCORE})"),
        ),
        (
            api,
            "`generate_passphrase`",
            alloc::format!(
                "({GENERATED_PASSPHRASE_WORDS} words, fixed {}-word list)",
                grouped(PASSPHRASE_WORD_LIST_LEN as u64)
            ),
        ),
        (
            format,
            "`format_version`",
            alloc::format!("({FORMAT_VERSION} for this contract)"),
        ),
        (
            format,
            "`m_cost`",
            alloc::format!(
                "{} ({} MiB) to the platform cap (native {} = {} MiB",
                grouped(u64::from(KDF_M_COST_MIN_KIB)),
                KDF_M_COST_MIN_KIB / KIB,
                grouped(u64::from(KDF_M_COST_NATIVE_CAP_KIB)),
                KDF_M_COST_NATIVE_CAP_KIB / KIB
            ),
        ),
        (
            format,
            "`t_cost`",
            alloc::format!("| {KDF_T_COST_MIN} to {KDF_T_COST_MAX} |"),
        ),
        (
            format,
            "`p_cost`",
            alloc::format!("| exactly {KDF_P_COST} |"),
        ),
        (
            format,
            "file header",
            alloc::format!(
                "`chunk_size` {} KiB to {} MiB",
                CHUNK_SIZE_MIN / KIB,
                CHUNK_SIZE_MAX / MIB
            ),
        ),
    ];
    statements
        .iter()
        .filter(|(contract, row, text)| !contract_row(contract, row).contains(text.as_str()))
        .map(|(_, row, text)| alloc::format!("{row}: {text}"))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn contract_file(name: &str) -> alloc::string::String {
    let path = alloc::format!(
        "{}/../../_docs/02_document/contracts/19_vault_core/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path} is not readable: {error}"))
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn constants_match_the_values_stated_in_the_contract_files() {
    // Arrange
    let api = contract_file("vault_core_api.md");
    let format = contract_file("vault_format.md");

    // Act
    let unstated = unstated_constants(&api, &format);

    // Assert
    assert!(
        unstated.is_empty(),
        "not stated by the contract: {unstated:?}"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn seeded_contract_value_drift_fails_the_constant_comparison() {
    // Arrange
    let api = contract_file("vault_core_api.md").replace("104,857,600", "104,857,601");
    let format = contract_file("vault_format.md").replace("| 3 to 10 |", "| 3 to 12 |");

    // Act
    let unstated = unstated_constants(&api, &format);

    // Assert
    assert_eq!(
        unstated,
        alloc::vec![
            "`max_file_bytes`: default 104,857,600 bytes".to_string(),
            "`t_cost`: | 3 to 10 |".to_string(),
        ]
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn grouping_matches_the_contract_number_style() {
    // Arrange
    let values = [0u64, 999, 1_000, 65_536, 104_857_600];

    // Act
    let texts: Vec<alloc::string::String> = values.iter().map(|value| grouped(*value)).collect();

    // Assert
    assert_eq!(texts, ["0", "999", "1,000", "65,536", "104,857,600"]);
}
