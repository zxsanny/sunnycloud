//! The public URL rule of 01 through the loader `serve` uses (moved from `sc_config`'s section, AZ-4419).

mod config_loader;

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

#[test]
fn an_https_public_url_starts_in_every_environment() {
    for environment in [
        Environment::Production,
        Environment::Test,
        Environment::Development,
    ] {
        assert_eq!(
            refusal_with(environment, Some("https://cloud.example"), false),
            None,
            "{environment:?}"
        );
    }
}

#[test]
fn a_missing_public_url_is_required() {
    let refused = refusal_with(Environment::Production, None, false);

    assert_eq!(refused, only("public_url", Reason::MissingRequired));
}

#[test]
fn a_public_url_without_a_scheme_is_malformed() {
    let refused = refusal_with(Environment::Production, Some("cloud.example"), false);

    assert_eq!(refused, only("public_url", Reason::WrongType));
}

#[test]
fn an_http_public_url_is_refused_in_production_and_in_test_without_the_development_flag() {
    for environment in [Environment::Production, Environment::Test] {
        let refused = refusal_with(environment, Some("http://cloud.example"), false);

        assert_eq!(
            refused,
            only("public_url", Reason::ForbiddenInRelease),
            "{environment:?}"
        );
    }
}

#[test]
fn an_http_public_url_starts_with_the_development_flag_in_test_and_development() {
    for environment in [Environment::Test, Environment::Development] {
        // Arrange
        let url = Some("http://cloud.example");

        // Act
        let started = refusal_with(environment, url, true);

        // Assert
        assert_eq!(started, None, "{environment:?}");
    }
}

#[test]
fn the_development_flag_is_refused_in_production_naming_the_key() {
    for url in ["http://cloud.example", "https://cloud.example"] {
        // Arrange
        let environment = Environment::Production;

        // Act
        let refused = refusal_with(environment, Some(url), true);

        // Assert
        assert_eq!(
            refused,
            only("allow_plain_http_dev", Reason::ForbiddenInRelease),
            "{url}"
        );
    }
}

#[test]
fn production_with_an_https_public_url_and_no_flag_starts() {
    // Arrange
    let url = Some("https://cloud.example");

    // Act
    let started = refusal_with(Environment::Production, url, false);

    // Assert
    assert_eq!(started, None);
}

#[test]
fn an_http_public_url_in_development_is_refused_without_the_flag_by_01s_rule() {
    // The deleted sc_config rule accepted it for `environment` development; 01 asks for the flag in every environment.
    let refused = refusal_with(
        Environment::Development,
        Some("http://cloud.example"),
        false,
    );

    assert_eq!(refused, only("public_url", Reason::ForbiddenInRelease));
}
