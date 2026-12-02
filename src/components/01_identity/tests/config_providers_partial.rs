//! A partly configured provider (AC-5): the section built from settings refuses the start naming every key the
//! provider lacks, a whole provider starts, and a secret given as a plain variable names the file form.

mod config_loader;
mod support;

use config_loader::{missing, sources};
use sc_config::{ApiSettings, ConfigSources, Environment, load};
use sunnycloud_identity::IdentityConfig;
use support::apple::SERVICES_ID;

/// The identity section of settings with the public URL, `env` and the secret files `secrets` (besides the
/// secrets the API section requires); no provider key is set unless `env` or `secrets` names it.
fn partial(env: &[(&str, &str)], secrets: &[&str]) -> IdentityConfig {
    let (_dir, sources) = partial_sources(env, secrets);
    let settings = load::<ApiSettings>(&sources)
        .unwrap_or_else(|error| panic!("the settings do not load: {error}"));
    IdentityConfig::from_settings(&settings)
}

/// The sources of [`partial`], with the scratch folder of its secret files (removed on drop).
fn partial_sources(env: &[(&str, &str)], secrets: &[&str]) -> (tempfile::TempDir, ConfigSources) {
    sources(
        Environment::Test,
        Some("https://sunnycloud.test"),
        env,
        secrets,
    )
}

#[test]
fn a_github_client_id_without_its_secret_refuses_the_start_naming_the_secret() {
    // Arrange
    let config = partial(&[("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client")], &[]);

    // Act
    let problems = config.validate();

    // Assert
    assert_eq!(problems, missing(&["provider_github_client_secret"]));
    assert!(
        problems[0]
            .to_string()
            .starts_with("provider_github_client_secret")
    );
}

#[test]
fn a_github_secret_without_its_client_id_refuses_the_start_naming_the_client_id() {
    // Arrange
    let config = partial(&[], &["provider_github_client_secret"]);

    // Act
    let problems = config.validate();

    // Assert
    assert_eq!(problems, missing(&["github_client_id"]));
}

#[test]
fn an_oidc_issuer_without_a_client_id_or_secret_refuses_the_start_naming_both() {
    // Arrange
    let config = partial(&[("SUNNYCLOUD_OIDC_ISSUER", "https://idp.test")], &[]);

    // Act
    let problems = config.validate();

    // Assert
    assert_eq!(
        problems,
        missing(&["oidc_client_id", "provider_oidc_client_secret"])
    );
}

#[test]
fn a_half_configured_provider_beside_a_whole_one_still_refuses_the_start() {
    // Arrange
    let config = partial(
        &[
            ("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client"),
            ("SUNNYCLOUD_APPLE_CLIENT_ID", SERVICES_ID),
        ],
        &["provider_github_client_secret"],
    );

    // Act
    let problems = config.validate();

    // Assert
    assert_eq!(
        problems,
        missing(&["apple_team_id", "apple_key_id", "apple_p8"])
    );
}

/// Variables, secret files and the provider kind they make.
type Whole = (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
    &'static str,
);

#[test]
fn every_key_of_a_provider_set_starts_and_lists_that_provider() {
    let cases: [Whole; 2] = [
        (
            &[("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client")],
            &["provider_github_client_secret"],
            "github",
        ),
        (
            &[
                ("SUNNYCLOUD_OIDC_ISSUER", "https://idp.test"),
                ("SUNNYCLOUD_OIDC_CLIENT_ID", "oidc-client"),
            ],
            &["provider_oidc_client_secret"],
            "oidc",
        ),
    ];
    for (env, secrets, kind) in cases {
        // Arrange
        let config = partial(env, secrets);

        // Act
        let problems = config.validate();

        // Assert
        let kinds: Vec<&str> = config.providers.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!((kinds, problems), (vec![kind], Vec::new()), "{kind}");
    }
}

#[test]
fn a_github_secret_given_as_a_plain_variable_refuses_the_start_naming_the_file_form() {
    // Arrange: the 2026-11-30 case, the secret set as a variable instead of a file.
    let (_dir, sources) = partial_sources(
        &[
            ("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client"),
            ("SUNNYCLOUD_PROVIDER_GITHUB_CLIENT_SECRET", "from-variable"),
        ],
        &[],
    );

    // Act
    let refused = load::<ApiSettings>(&sources).expect_err("a secret needs a file");

    // Assert
    let message = refused.to_string();
    assert!(
        message.contains("SUNNYCLOUD_PROVIDER_GITHUB_CLIENT_SECRET_FILE"),
        "{message}"
    );
    assert!(!message.contains("from-variable"), "{message}");
}
