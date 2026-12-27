//! The duration ceilings of 01's keys are `sc_config`'s, bound in every environment (AZ-4431): the loader refuses
//! the start naming the key, and `IdentityConfig::validate` has no ceiling check of its own.

use crate::config_loader;

use config_loader::{refusal, sources};
use sc_config::{Environment, KeyProblem, Reason};

const ENVIRONMENTS: [Environment; 3] = [
    Environment::Production,
    Environment::Test,
    Environment::Development,
];

fn refusal_with(environment: Environment, ttls: &[(&str, &str)]) -> Option<Vec<KeyProblem>> {
    let mut env = vec![("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client")];
    env.extend_from_slice(ttls);
    let (_dir, sources) = sources(
        environment,
        Some("https://sunnycloud.test"),
        &env,
        &["provider_github_client_secret"],
    );
    refusal(&sources)
}

fn out_of_range(key: &str, max: &str) -> KeyProblem {
    KeyProblem::new(
        key,
        Reason::OutOfRange {
            min: "0s".to_owned(),
            max: max.to_owned(),
        },
    )
}

/// The old `device_code_ttl_above_ten_minutes_is_refused_naming_the_key_in_every_environment`,
/// `session_cache_ttl_above_three_seconds_is_refused_naming_the_key_in_every_environment` and
/// `both_ceilings_are_reported_together`.
#[test]
fn the_duration_ceilings_refuse_naming_the_key_in_every_environment_and_are_reported_together() {
    // Arrange
    let rows = [
        (
            "device_code_ttl",
            [("SUNNYCLOUD_DEVICE_CODE_TTL", "601s")],
            [("SUNNYCLOUD_DEVICE_CODE_TTL", "10m")],
            "10m",
        ),
        (
            "session_cache_ttl",
            [("SUNNYCLOUD_SESSION_CACHE_TTL", "3001ms")],
            [("SUNNYCLOUD_SESSION_CACHE_TTL", "3s")],
            "3s",
        ),
    ];
    let both = [
        ("SUNNYCLOUD_DEVICE_CODE_TTL", "11m"),
        ("SUNNYCLOUD_SESSION_CACHE_TTL", "4s"),
    ];

    // Act and Assert
    for (key, above, at, max) in rows {
        for environment in ENVIRONMENTS {
            let refused = refusal_with(environment, &above);
            let accepted = refusal_with(environment, &at);

            assert_eq!(
                refused,
                Some(vec![out_of_range(key, max)]),
                "{key} above its ceiling: {environment:?}"
            );
            assert_eq!(accepted, None, "{key} at its ceiling: {environment:?}");
        }
    }
    let mut problems = refusal_with(Environment::Test, &both).expect("both ceilings refused");
    problems.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(
        problems,
        vec![
            out_of_range("device_code_ttl", "10m"),
            out_of_range("session_cache_ttl", "3s")
        ],
        "both ceilings are reported together"
    );
}
