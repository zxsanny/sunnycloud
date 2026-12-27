//! Provider start rules of 01 through the loader `serve` uses (moved from `sc_config`'s section, AZ-4419): the
//! refusal names the keys a partly configured provider lacks.

use crate::config_loader;

use config_loader::{missing, refusal, sources};
use sc_config::Environment;

fn problems_of(env: &[(&str, &str)], secrets: &[&str]) -> Option<Vec<sc_config::KeyProblem>> {
    let (_dir, sources) = sources(
        Environment::Test,
        Some("https://cloud.example"),
        env,
        secrets,
    );
    refusal(&sources)
}

/// The refusing rows of the old tests `no_provider_key_at_all_refuses_the_start_naming_providers`,
/// `an_oidc_issuer_and_client_id_without_the_secret_name_the_secret`,
/// `an_apple_provider_without_its_key_file_names_the_missing_key` and
/// `an_apple_provider_without_its_team_id_or_key_id_names_each_missing_key`.
/// Case, variables set, files set, keys expected in the refusal.
type Row<'a> = (
    &'a str,
    &'a [(&'a str, &'a str)],
    &'a [&'a str],
    &'a [&'a str],
);

#[test]
fn a_provider_set_the_loader_refuses_names_each_missing_key() {
    // Arrange
    let rows: [Row; 4] = [
        ("no provider key at all", &[], &[], &["providers"]),
        (
            "an oidc issuer and client id without the secret",
            &[
                ("SUNNYCLOUD_OIDC_ISSUER", "https://idp.example"),
                ("SUNNYCLOUD_OIDC_CLIENT_ID", "client"),
            ],
            &[],
            &["provider_oidc_client_secret"],
        ),
        (
            "an apple provider without its key file",
            &[
                ("SUNNYCLOUD_APPLE_CLIENT_ID", "services.id"),
                ("SUNNYCLOUD_APPLE_TEAM_ID", "TEAM123456"),
                ("SUNNYCLOUD_APPLE_KEY_ID", "KEYID12345"),
            ],
            &[],
            &["apple_p8"],
        ),
        (
            "an apple provider without its team id or key id",
            &[("SUNNYCLOUD_APPLE_CLIENT_ID", "services.id")],
            &["apple_p8"],
            &["apple_team_id", "apple_key_id"],
        ),
    ];

    for (case, env, secrets, lacking) in rows {
        // Act
        let refused = problems_of(env, secrets);

        // Assert
        assert_eq!(refused, Some(missing(lacking)), "{case}");
    }
}

#[test]
fn oidc_alone_starts() {
    let started = problems_of(
        &[
            ("SUNNYCLOUD_OIDC_ISSUER", "https://idp.example"),
            ("SUNNYCLOUD_OIDC_CLIENT_ID", "client"),
        ],
        &["provider_oidc_client_secret"],
    );

    assert_eq!(started, None);
}
