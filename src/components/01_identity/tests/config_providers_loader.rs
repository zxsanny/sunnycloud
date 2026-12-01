//! Provider start rules of 01 through the loader `serve` uses (moved from `sc_config`'s section, AZ-4419): the
//! refusal names the keys a partly configured provider lacks.

mod config_loader;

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

#[test]
fn no_provider_key_at_all_refuses_the_start_naming_providers() {
    let refused = problems_of(&[], &[]);

    assert_eq!(refused, Some(missing(&["providers"])));
}

#[test]
fn an_oidc_issuer_and_client_id_without_the_secret_name_the_secret() {
    let refused = problems_of(
        &[
            ("SUNNYCLOUD_OIDC_ISSUER", "https://idp.example"),
            ("SUNNYCLOUD_OIDC_CLIENT_ID", "client"),
        ],
        &[],
    );

    assert_eq!(refused, Some(missing(&["provider_oidc_client_secret"])));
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

#[test]
fn an_apple_provider_without_its_key_file_names_the_missing_key() {
    let refused = problems_of(
        &[
            ("SUNNYCLOUD_APPLE_CLIENT_ID", "services.id"),
            ("SUNNYCLOUD_APPLE_TEAM_ID", "TEAM123456"),
            ("SUNNYCLOUD_APPLE_KEY_ID", "KEYID12345"),
        ],
        &[],
    );

    assert_eq!(refused, Some(missing(&["apple_p8"])));
}

#[test]
fn an_apple_provider_without_its_team_id_or_key_id_names_each_missing_key() {
    let refused = problems_of(
        &[("SUNNYCLOUD_APPLE_CLIENT_ID", "services.id")],
        &["apple_p8"],
    );

    assert_eq!(refused, Some(missing(&["apple_team_id", "apple_key_id"])));
}
