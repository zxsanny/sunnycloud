use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Loads `keys` the way `load` does from the environment of a process given `vars`, the secrets written to files
/// under a fresh folder that is removed once the load has read them.
fn scoped_load(
    vars: &[(&str, &str)],
    secrets: &[(&str, &str)],
    load: impl FnOnce(&ConfigSources) -> Result<Arc<ServeSettings>, ConfigError>,
) -> Result<Arc<ServeSettings>, ConfigError> {
    let dir = std::env::temp_dir().join(format!(
        "sc-scoped-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir is writable");
    let mut env: BTreeMap<String, String> = vars
        .iter()
        .map(|(key, value)| (format!("SUNNYCLOUD_{key}"), (*value).to_owned()))
        .collect();
    for (key, value) in secrets {
        let path = dir.join(key);
        std::fs::write(&path, value).expect("secret file is writable");
        env.insert(
            format!("SUNNYCLOUD_{}_FILE", key.to_ascii_uppercase()),
            path.display().to_string(),
        );
    }
    let sources = ConfigSources {
        env: env.into_iter().collect(),
        ..ConfigSources::default()
    };
    let loaded = load(&sources);
    std::fs::remove_dir_all(&dir).expect("temp dir is removable");
    loaded
}

#[test]
fn invite_keys_load_with_no_provider_and_a_bad_value_of_another_section() {
    // Arrange: no provider, no worker token, no blob root, an invalid blobstore value.
    let vars = [
        ("PUBLIC_URL", "https://cloud.example.org"),
        ("GC_INTERVAL", "soon"),
    ];
    let secrets = [("db_api_url", "postgres://api@127.0.0.1/sunnycloud")];

    // Act
    let loaded = scoped_load(&vars, &secrets, |sources| {
        load_scoped(sources, &ConfigCheck::Services(INVITES).keys())
    });

    // Assert
    let settings = loaded.expect("the invite commands' keys load");
    assert_eq!(settings.public_url, "https://cloud.example.org");
}

#[test]
fn keyring_keys_still_refuse_a_bad_value_of_their_own_section() {
    // Arrange
    let vars = [("BLOB_ROOT", "/srv/blobs"), ("GC_INTERVAL", "soon")];
    let secrets = [
        ("db_api_url", "postgres://api@127.0.0.1/sunnycloud"),
        ("master_key_file", "/run/keys/master.key"),
    ];

    // Act
    let refused = scoped_load(&vars, &secrets, |sources| {
        load_scoped(sources, &ConfigCheck::Services(KEYRING).keys())
    });

    // Assert
    match refused {
        Err(ConfigError::Invalid(problems)) => {
            let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
            assert_eq!(keys, ["gc_interval"]);
        }
        other => panic!("expected the gc_interval refusal, got {other:?}"),
    }
}

#[test]
fn a_half_configured_provider_refuses_serve_but_not_the_invite_commands() {
    // Arrange: the GitHub client id without its secret file.
    let vars = [
        ("PUBLIC_URL", "https://cloud.example.org"),
        ("GITHUB_CLIENT_ID", "gh-client"),
    ];
    let secrets = [("db_api_url", "postgres://api@127.0.0.1/sunnycloud")];

    // Act
    let invites = scoped_load(&vars, &secrets, |sources| {
        load_scoped(sources, &ConfigCheck::Services(INVITES).keys())
    });
    let serve = scoped_load(&vars, &secrets, load_serve);

    // Assert
    assert!(invites.is_ok(), "{invites:?}");
    match serve {
        Err(ConfigError::Invalid(problems)) => {
            assert!(
                problems
                    .iter()
                    .any(|p| p.key == "provider_github_client_secret"),
                "{problems:?}"
            );
        }
        other => panic!("expected a refusal naming the missing secret, got {other:?}"),
    }
}

#[test]
fn serve_keeps_the_rule_that_a_provider_is_configured() {
    // Arrange
    let vars = [("PUBLIC_URL", "https://cloud.example.org")];
    let secrets = [("db_api_url", "postgres://api@127.0.0.1/sunnycloud")];

    // Act
    let refused = scoped_load(&vars, &secrets, load_serve);

    // Assert
    match refused {
        Err(ConfigError::Invalid(problems)) => {
            assert!(problems.iter().any(|p| p.key == PROVIDERS_RULE));
        }
        other => panic!("expected a refusal naming the provider rule, got {other:?}"),
    }
}
