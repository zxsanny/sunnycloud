//! AC-5: defaults of the vault section, read and never waited for, and the refusal of a value that is not a
//! positive byte size, naming the key. No database is used.

use sc_config::{ConfigError, KeyProblem, Reason};
use sunnycloud_vault_service::VaultConfig;

use crate::settings::load_settings;

const MIB: u64 = 1 << 20;

fn config_from(extra: &[(&str, &str)]) -> VaultConfig {
    let settings = load_settings(extra)
        .unwrap_or_else(|error| panic!("the test settings do not load: {error}"));
    VaultConfig::from_settings(&settings)
        .unwrap_or_else(|error| panic!("the vault section is refused: {error}"))
}

fn refused_keys(extra: &[(&str, &str)]) -> Vec<String> {
    match load_settings(extra) {
        Err(ConfigError::Invalid(problems)) => {
            problems.iter().map(|problem| problem.key.clone()).collect()
        }
        other => panic!("expected a refused start, got {other:?}"),
    }
}

#[test]
fn no_vault_keys_give_the_documented_defaults() {
    // Arrange
    let no_vault_keys = [];

    // Act
    let config = config_from(&no_vault_keys);

    // Assert
    assert_eq!(config.max_vault_file_bytes, 104_857_600);
    assert_eq!(config.max_vault_header_bytes, 1024);
}

#[test]
fn set_keys_replace_the_defaults() {
    // Arrange
    let keys = [
        ("SUNNYCLOUD_MAX_VAULT_FILE_BYTES", "200MiB"),
        ("SUNNYCLOUD_MAX_VAULT_HEADER_BYTES", "2048"),
    ];

    // Act
    let config = config_from(&keys);

    // Assert
    assert_eq!(config.max_vault_file_bytes, 200 * MIB);
    assert_eq!(config.max_vault_header_bytes, 2048);
}

#[test]
fn a_zero_negative_or_non_size_value_is_refused_naming_its_key() {
    // Arrange
    let zero_keys = [
        ("SUNNYCLOUD_MAX_VAULT_FILE_BYTES", "0"),
        ("SUNNYCLOUD_MAX_VAULT_HEADER_BYTES", "0"),
    ];
    let negative_keys = [
        ("SUNNYCLOUD_MAX_VAULT_FILE_BYTES", "-1"),
        ("SUNNYCLOUD_MAX_VAULT_HEADER_BYTES", "-1"),
    ];
    let non_size_keys = [
        ("SUNNYCLOUD_MAX_VAULT_FILE_BYTES", "lots"),
        ("SUNNYCLOUD_MAX_VAULT_HEADER_BYTES", "12XB"),
    ];
    let zero_settings = load_settings(&zero_keys)
        .unwrap_or_else(|error| panic!("the test settings do not load: {error}"));

    // Act
    let zero_result = VaultConfig::from_settings(&zero_settings);
    let negative_refused = refused_keys(&negative_keys);
    let non_size_refused = refused_keys(&non_size_keys);

    // Assert
    let out_of_range = |key: &str| {
        KeyProblem::new(
            key,
            Reason::OutOfRange {
                min: "1B".to_owned(),
                max: "no ceiling".to_owned(),
            },
        )
    };
    let Err(ConfigError::Invalid(problems)) = zero_result else {
        panic!("zero: expected a refused section, got {zero_result:?}");
    };
    assert_eq!(
        problems,
        [
            out_of_range("max_vault_file_bytes"),
            out_of_range("max_vault_header_bytes"),
        ],
        "zero"
    );
    assert!(
        problems[0].to_string().starts_with("max_vault_file_bytes"),
        "zero names the file key"
    );
    assert!(
        problems[1]
            .to_string()
            .starts_with("max_vault_header_bytes"),
        "zero names the header key"
    );
    assert_eq!(
        negative_refused,
        ["max_vault_file_bytes", "max_vault_header_bytes"],
        "negative, refused at load"
    );
    assert_eq!(
        non_size_refused,
        ["max_vault_file_bytes", "max_vault_header_bytes"],
        "not a size, refused at load"
    );
}
