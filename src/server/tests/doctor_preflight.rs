//! AZ-3807 AC-3 against the real binary: `doctor --pre-flight` runs the pre-flight checks without dialling the
//! database, which here is a listener nobody should reach.

use crate::config_support;

use std::fs;
use std::net::TcpListener;
use std::process::{Command, Stdio};

use config_support::Setup;

#[test]
fn pre_flight_lists_the_key_and_volume_checks_and_never_dials_the_database() {
    // Arrange: a database port that records any connection, a blob volume and a valid 32-byte key file.
    let database = TcpListener::bind("127.0.0.1:0").expect("a loopback port is free");
    database
        .set_nonblocking(true)
        .expect("the listener can be polled");
    let port = database.local_addr().expect("bound address").port();
    let mut setup = Setup::valid(port);
    let volume = setup.dir.join("blobs");
    fs::create_dir_all(&volume).expect("blob volume");
    let key = setup.dir.join("master.key");
    fs::write(&key, [0x5au8; 32]).expect("key file");
    setup
        .set("blob_root", &volume.display().to_string())
        .secret("master_key_file", &key.display().to_string());
    // The one provider is a local OIDC issuer nobody answers for, so the test needs no network.
    setup
        .remove("github_client_id")
        .without_secret("provider_github_client_secret");
    setup
        .set("oidc_issuer", "http://127.0.0.1:1")
        .set("oidc_client_id", "client")
        .set("environment", "development")
        .set("allow_plain_http_dev", "true")
        .secret("provider_oidc_client_secret", "oidc-secret");

    // Act
    let output = Command::new(env!("CARGO_BIN_EXE_sunnycloud"))
        .args(["doctor", "--pre-flight"])
        .env_clear()
        .envs(&setup.env)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the binary runs");

    // Assert
    let stdout = String::from_utf8(output.stdout).expect("UTF-8");
    let stderr = String::from_utf8(output.stderr).expect("UTF-8");
    assert!(database.accept().is_err(), "the database was dialled");
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{:?}: {stderr}",
        output.status.code()
    );
    assert!(stdout.contains("check: master_key"), "{stdout}");
    assert!(stdout.contains("check: blob_volume"), "{stdout}");
    assert!(stdout.contains("check: identity_providers"), "{stdout}");
    assert!(
        stdout.contains("https://cloud.sunnycloud.invalid/api/v1/auth/providers/oidc/callback"),
        "{stdout}"
    );
    assert!(!stdout.contains("check: database"), "{stdout}");
    assert!(!stdout.contains("check: identity_setup"), "{stdout}");
    assert!(!stdout.contains("media_worker"), "{stdout}");
    assert!(!stdout.contains("blob_files_missing"), "{stdout}");
}

/// `doctor --pre-flight` with `setup` and `extra` variables; stdout, stderr and the exit code.
fn pre_flight(setup: &Setup, extra: &[(&str, &str)]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sunnycloud"))
        .args(["doctor", "--pre-flight"])
        .env_clear()
        .envs(&setup.env)
        .envs(extra.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the binary runs");
    (
        output.status.code(),
        String::from_utf8(output.stdout).expect("UTF-8"),
        String::from_utf8(output.stderr).expect("UTF-8"),
    )
}

/// A blob volume, a valid key file and one local OIDC provider nobody answers for.
fn local_setup() -> Setup {
    let mut setup = Setup::valid(1);
    let volume = setup.dir.join("blobs");
    fs::create_dir_all(&volume).expect("blob volume");
    let key = setup.dir.join("master.key");
    fs::write(&key, [0x5au8; 32]).expect("key file");
    setup
        .set("blob_root", &volume.display().to_string())
        .secret("master_key_file", &key.display().to_string());
    setup
        .remove("github_client_id")
        .without_secret("provider_github_client_secret");
    setup
        .set("oidc_issuer", "http://127.0.0.1:1")
        .set("oidc_client_id", "client")
        .set("environment", "development")
        .set("allow_plain_http_dev", "true")
        .secret("provider_oidc_client_secret", "oidc-secret");
    setup
}

#[test]
fn with_no_ca_loadable_the_other_checks_run_and_the_providers_check_fails_naming_the_ca() {
    // Arrange: SSL_CERT_FILE replaces the system store with an empty file, so no CA loads.
    let setup = local_setup();
    let empty = setup.dir.join("empty-ca.pem");
    fs::write(&empty, "").expect("empty CA file");
    let empty = empty.display().to_string();

    // Act
    let (code, stdout, stderr) = pre_flight(&setup, &[("SSL_CERT_FILE", empty.as_str())]);

    // Assert
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stdout.contains("check: master_key"), "{stdout}{stderr}");
    assert!(stdout.contains("check: blob_volume"), "{stdout}");
    assert!(stdout.contains("check: identity_providers"), "{stdout}");
    assert!(stdout.contains("trusts no CA"), "{stdout}");
    assert!(stdout.contains("SSL_CERT_FILE"), "{stdout}");
}

#[test]
fn a_half_configured_provider_is_a_configuration_finding_naming_the_missing_key() {
    // Arrange: the GitHub client id beside the OIDC provider, without its secret file.
    let mut setup = local_setup();
    setup.set("github_client_id", "client-id");

    // Act
    let (code, stdout, stderr) = pre_flight(&setup, &[]);

    // Assert
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stdout.contains("check: configuration"), "{stdout}{stderr}");
    assert!(stdout.contains("provider_github_client_secret"), "{stdout}");
}

#[test]
fn a_plain_secret_variable_is_a_configuration_finding_naming_the_file_form_and_never_its_value() {
    // Arrange: a worker token given as a plain variable, with a marker value that must never be printed.
    let setup = local_setup();
    let marker = "plain-secret-marker-7731";

    // Act
    let (code, stdout, stderr) = pre_flight(&setup, &[("SUNNYCLOUD_WORKER_API_TOKEN", marker)]);

    // Assert
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stdout.contains("check: configuration"), "{stdout}{stderr}");
    assert!(
        stdout.contains("SUNNYCLOUD_WORKER_API_TOKEN_FILE"),
        "{stdout}"
    );
    assert!(
        !stdout.contains(marker) && !stderr.contains(marker),
        "{stdout}{stderr}"
    );
}
