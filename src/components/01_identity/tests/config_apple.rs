//! The Apple provider rules of the identity section (AC-5): the key file, team id and key id are required and
//! checked by `IdentityConfig::validate` and `IdentityProvidersCheck`, and the Apple keys of the settings make
//! the provider.

use crate::config_validate;
use crate::support;

use config_validate::{keys, refused_then_accepted, valid};
use sunnycloud_identity::{IdentityConfig, IdentityError, IdentityProvidersCheck};
use support::apple::{APPLE, KEY_ID, SERVICES_ID, TEAM_ID, TeamKey};
use support::load_settings;

fn apple_valid() -> IdentityConfig {
    let mut config = valid();
    config.providers = vec![TeamKey::generate().provider()];
    config
}

/// The old `an_apple_provider_without_its_key_file_is_refused_naming_the_provider_entry` and
/// `an_apple_provider_without_a_team_id_or_key_id_or_with_a_malformed_team_id_is_refused_naming_it`: each break is
/// refused naming its key and accepted once fixed.
#[test]
fn an_apple_provider_without_its_key_file_team_id_or_key_id_or_with_a_malformed_team_id_is_refused_naming_it()
 {
    // Arrange
    let good = apple_valid().providers;

    // Act and Assert
    refused_then_accepted(
        apple_valid(),
        "providers[0].client_secret",
        |config| config.providers[0].client_secret = sc_config::Secret::new("  \n".to_owned()),
        |config| config.providers = good,
    );
    for (key, broken) in [
        ("providers[0].team_id", None),
        ("providers[0].team_id", Some("SHORT")),
        ("providers[0].team_id", Some("TEAM-23456")),
    ] {
        refused_then_accepted(
            apple_valid(),
            key,
            |config| config.providers[0].team_id = broken.map(str::to_owned),
            |config| config.providers[0].team_id = Some(TEAM_ID.to_owned()),
        );
    }
    refused_then_accepted(
        apple_valid(),
        "providers[0].key_id",
        |config| config.providers[0].key_id = None,
        |config| config.providers[0].key_id = Some(KEY_ID.to_owned()),
    );
}

#[test]
fn a_key_file_that_is_not_an_ec_key_refuses_the_start_naming_the_provider_entry_without_echoing_it()
{
    // Arrange
    let mut config = apple_valid();
    config.providers[0].client_secret = sc_config::Secret::new("not-a-key-file".to_owned());

    // Act
    let result = IdentityProvidersCheck::new(sc_testdb::clock_at_start(), &config);

    // Assert
    let Err(IdentityError::Config(problems)) = result else {
        panic!("expected a config refusal");
    };
    assert_eq!(keys(&problems), ["providers[0].client_secret"]);
    assert!(!problems[0].to_string().contains("not-a-key-file"));
}

/// The old `an_apple_provider_with_its_key_team_id_and_key_id_is_valid` (the first step) and
/// `the_apple_keys_of_the_settings_make_an_apple_provider_after_github`.
#[test]
fn an_apple_provider_with_its_keys_is_valid_and_the_apple_keys_of_the_settings_make_it_after_github()
 {
    // Arrange
    let valid_problems = apple_valid().validate();
    let team = TeamKey::generate();
    let dir = tempfile::tempdir().expect("scratch dir");
    let file = dir.path().join("apple_p8");
    std::fs::write(&file, &team.p8).expect("write the key file");
    let file_path = file.to_string_lossy().into_owned();

    // Act
    let settings = load_settings(&[
        ("SUNNYCLOUD_APPLE_CLIENT_ID", SERVICES_ID),
        ("SUNNYCLOUD_APPLE_TEAM_ID", TEAM_ID),
        ("SUNNYCLOUD_APPLE_KEY_ID", KEY_ID),
        ("SUNNYCLOUD_APPLE_P8_FILE", file_path.as_str()),
    ]);
    let config = IdentityConfig::from_settings(&settings);

    // Assert
    assert_eq!(
        valid_problems,
        Vec::new(),
        "an apple provider with its key, team id and key id is valid"
    );
    let kinds: Vec<&str> = config.providers.iter().map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["github", APPLE]);
    let apple = &config.providers[1];
    assert_eq!(
        (
            apple.client_id.as_str(),
            apple.team_id.as_deref(),
            apple.key_id.as_deref()
        ),
        (SERVICES_ID, Some(TEAM_ID), Some(KEY_ID))
    );
    assert_eq!(apple.client_secret.expose().as_str(), team.p8.trim_end());
    assert_eq!(config.validate(), Vec::new());
}
