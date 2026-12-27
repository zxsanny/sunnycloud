//! The public URL rule of 01 through the loader `serve` uses (moved from `sc_config`'s section, AZ-4419).

use crate::config_loader;

use config_loader::{refusal, sources};
use sc_config::{Environment, KeyProblem, Reason};

const GITHUB: [(&str, &str); 1] = [("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client")];
const PLAIN_HTTP_DEV: (&str, &str) = ("SUNNYCLOUD_ALLOW_PLAIN_HTTP_DEV", "on");

fn refusal_with(
    environment: Environment,
    url: Option<&str>,
    plain_http_dev: bool,
) -> Option<Vec<KeyProblem>> {
    let mut env = GITHUB.to_vec();
    if plain_http_dev {
        env.push(PLAIN_HTTP_DEV);
    }
    let (_dir, sources) = sources(environment, url, &env, &["provider_github_client_secret"]);
    refusal(&sources)
}

fn only(key: &str, reason: Reason) -> Option<Vec<KeyProblem>> {
    Some(vec![KeyProblem::new(key, reason)])
}

/// The starting rows of the old tests `an_https_public_url_starts_in_every_environment`,
/// `an_http_public_url_starts_with_the_development_flag_in_test_and_development` and
/// `production_with_an_https_public_url_and_no_flag_starts`.
#[test]
fn a_public_url_that_01s_rule_allows_starts() {
    // Arrange
    let mut rows = Vec::new();
    for environment in [
        Environment::Production,
        Environment::Test,
        Environment::Development,
    ] {
        rows.push((
            "an https public url",
            environment,
            "https://cloud.example",
            false,
        ));
    }
    for environment in [Environment::Test, Environment::Development] {
        rows.push((
            "an http public url with the development flag",
            environment,
            "http://cloud.example",
            true,
        ));
    }

    for (case, environment, url, flag) in rows {
        // Act
        let started = refusal_with(environment, Some(url), flag);

        // Assert
        assert_eq!(started, None, "{case}: {environment:?}");
    }
}

/// The refusing rows of the old tests `a_missing_public_url_is_required`, `a_public_url_without_a_scheme_is_malformed`,
/// `an_http_public_url_is_refused_in_production_and_in_test_without_the_development_flag`,
/// `the_development_flag_is_refused_in_production_naming_the_key` and
/// `an_http_public_url_in_development_is_refused_without_the_flag_by_01s_rule` (01 asks for the flag in every
/// environment; the deleted `sc_config` rule accepted it for development).
#[test]
fn a_public_url_that_01s_rule_refuses_names_the_key_and_the_reason() {
    // Arrange
    let public_url = |reason| only("public_url", reason);
    let rows = [
        (
            "a missing public url",
            Environment::Production,
            None,
            false,
            public_url(Reason::MissingRequired),
        ),
        (
            "a public url without a scheme",
            Environment::Production,
            Some("cloud.example"),
            false,
            public_url(Reason::WrongType),
        ),
        (
            "an http public url in production without the flag",
            Environment::Production,
            Some("http://cloud.example"),
            false,
            public_url(Reason::ForbiddenInRelease),
        ),
        (
            "an http public url in test without the flag",
            Environment::Test,
            Some("http://cloud.example"),
            false,
            public_url(Reason::ForbiddenInRelease),
        ),
        (
            "the development flag with an http url in production",
            Environment::Production,
            Some("http://cloud.example"),
            true,
            only("allow_plain_http_dev", Reason::ForbiddenInRelease),
        ),
        (
            "the development flag with an https url in production",
            Environment::Production,
            Some("https://cloud.example"),
            true,
            only("allow_plain_http_dev", Reason::ForbiddenInRelease),
        ),
        (
            "an http public url in development without the flag",
            Environment::Development,
            Some("http://cloud.example"),
            false,
            public_url(Reason::ForbiddenInRelease),
        ),
    ];

    for (case, environment, url, flag, expected) in rows {
        // Act
        let refused = refusal_with(environment, url, flag);

        // Assert
        assert_eq!(refused, expected, "{case}: {environment:?}");
    }
}
