//! A partly configured provider (AC-5): the section built from settings refuses the start naming every key the
//! provider lacks, a whole provider starts, and a secret given as a plain variable names the file form.

use crate::config_loader;
use crate::support;

use config_loader::{missing, sources};
use sc_config::{ApiSettings, ConfigSources, Environment, load};
use sunnycloud_identity::{GOOGLE_ISSUER, GOOGLE_REVOCATION_URL, IdentityConfig};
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

/// The refusing rows of the old tests `a_github_client_id_without_its_secret_refuses_the_start_naming_the_secret`,
/// `a_github_secret_without_its_client_id_refuses_the_start_naming_the_client_id`,
/// `an_oidc_issuer_without_a_client_id_or_secret_refuses_the_start_naming_both` and
/// `a_half_configured_provider_beside_a_whole_one_still_refuses_the_start`, and of
/// `a_github_secret_given_as_a_plain_variable_refuses_the_start_naming_the_file_form`.
/// Case, variables set, files set, reasons expected.
type Row<'a> = (
    &'a str,
    &'a [(&'a str, &'a str)],
    &'a [&'a str],
    &'a [&'a str],
);

#[test]
fn a_partly_configured_provider_refuses_the_start_naming_what_it_lacks() {
    // Arrange
    let rows: [Row; 4] = [
        (
            "a github client id without its secret",
            &[("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client")],
            &[],
            &["provider_github_client_secret"],
        ),
        (
            "a github secret without its client id",
            &[],
            &["provider_github_client_secret"],
            &["github_client_id"],
        ),
        (
            "an oidc issuer without a client id or secret",
            &[("SUNNYCLOUD_OIDC_ISSUER", "https://idp.test")],
            &[],
            &["oidc_client_id", "provider_oidc_client_secret"],
        ),
        (
            "a half configured provider beside a whole one",
            &[
                ("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client"),
                ("SUNNYCLOUD_APPLE_CLIENT_ID", SERVICES_ID),
            ],
            &["provider_github_client_secret"],
            &["apple_team_id", "apple_key_id", "apple_p8"],
        ),
    ];

    for (case, env, secrets, lacking) in rows {
        // Act
        let problems = partial(env, secrets).validate();

        // Assert
        assert_eq!(problems, missing(lacking), "{case}");
        assert!(
            problems[0].to_string().starts_with(lacking[0]),
            "{case}: {}",
            problems[0]
        );
    }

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
        "a github secret given as a plain variable: {message}"
    );
    assert!(
        !message.contains("from-variable"),
        "a github secret given as a plain variable: {message}"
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

/// AZ-4722: the two secret files of the Google Drive import go together; both turn it on with Google's endpoints.
#[test]
fn one_google_drive_client_file_alone_refuses_the_start_and_both_turn_the_import_on() {
    // Arrange
    let github: &[(&str, &str)] = &[("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client")];
    let rows: [(&str, &[&str], &[&str]); 2] = [
        (
            "the client id file alone",
            &["provider_github_client_secret", "google_drive_client_id"],
            &["google_drive_client_secret"],
        ),
        (
            "the client secret file alone",
            &[
                "provider_github_client_secret",
                "google_drive_client_secret",
            ],
            &["google_drive_client_id"],
        ),
    ];

    for (case, secrets, lacking) in rows {
        // Act
        let problems = partial(github, secrets).validate();

        // Assert
        assert_eq!(problems, missing(lacking), "{case}");
    }

    // Act
    let both = partial(
        github,
        &[
            "provider_github_client_secret",
            "google_drive_client_id",
            "google_drive_client_secret",
        ],
    );
    let neither = partial(github, &["provider_github_client_secret"]);

    // Assert
    assert!(both.validate().is_empty(), "{:?}", both.validate());
    let drive = both.google_drive.expect("both files turn the import on");
    assert_eq!(drive.issuer, GOOGLE_ISSUER);
    assert_eq!(drive.revocation_url, GOOGLE_REVOCATION_URL);
    assert!(neither.google_drive.is_none(), "no file: the import is off");
}
