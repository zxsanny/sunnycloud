//! AZ-3791 AC-1 to AC-4 against the real `sunnycloud serve` binary on PostgreSQL 18 and a real blob volume: the
//! start steps in their documented order and `/readyz` 200 within 10 s, and each refusal (newer or pending
//! schema, master key problems, the schema owner's URL) exits non-zero before any listener accepts. AZ-4416: the
//! `update_url` key reaches the version gate, and a minimum client version without a usable URL refuses the start.

mod root_support;
mod serve_support;

use std::fs;
use std::time::Duration;

use serve_support::http::send;
use serve_support::{Refused, START_STEPS, Stack, json_lines, positions};
use sqlx::Connection;
use uuid::Uuid;

const WITHIN: Duration = Duration::from_secs(10);
const FUTURE: i64 = 99_990_101_000_000;
const ME: &str = "/api/v1/accounts/me";
const SERVER_INFO: &str = "/api/v1/server-info";

fn assert_refused(refused: &Refused, names: &[&str]) {
    let stderr = refused.exited.stderr_text();
    assert_eq!(refused.exited.code, Some(2), "{stderr}");
    assert!(
        refused.exited.elapsed < WITHIN,
        "{:?}",
        refused.exited.elapsed
    );
    assert!(
        !refused.accepted,
        "a listener accepted before the refusal:\n{stderr}"
    );
    for name in names {
        assert!(stderr.contains(name), "`{name}` missing from:\n{stderr}");
    }
    let messages = refused.exited.messages();
    assert!(
        !messages
            .iter()
            .any(|message| message == "serve start: listeners"),
        "{messages:#?}"
    );
}

/// The `_sqlx_migrations` rows as text, to show `serve` changed none.
async fn migrations(stack: &Stack) -> String {
    let mut admin = stack.root.db.admin().await;
    let rows: String = sqlx::query_scalar(
        "SELECT string_agg(version::text || ':' || success::text || ':' || encode(checksum, 'hex'), ',' \
         ORDER BY version) FROM _sqlx_migrations",
    )
    .fetch_one(&mut admin)
    .await
    .expect("migration rows");
    admin.close().await.expect("close admin connection");
    rows
}

#[tokio::test(flavor = "multi_thread")]
async fn start_steps_are_logged_in_order_and_readyz_is_200_within_10s() {
    // Arrange
    let stack = Stack::new().await;
    let mut server = stack.spawn();

    // Act
    let ready_after = server.wait_ready(stack.ports.ops, WITHIN);
    server.signal("TERM");
    let exited = server.wait_exit(Duration::from_secs(10));

    // Assert
    assert!(ready_after < WITHIN, "{ready_after:?}");
    assert_eq!(exited.code, Some(0), "{}", exited.stderr_text());
    let messages = exited.messages();
    let at = positions(&messages, &START_STEPS);
    assert!(
        at.windows(2).all(|pair| pair[0] < pair[1]),
        "out of order: {messages:#?}"
    );
    let stamps: Vec<String> = json_lines(&exited.stderr)
        .iter()
        .filter(|line| {
            line["msg"]
                .as_str()
                .is_some_and(|msg| START_STEPS.contains(&msg))
        })
        .map(|line| line["ts"].as_str().expect("ts").to_owned())
        .collect();
    assert_eq!(stamps.len(), START_STEPS.len());
    assert!(
        stamps.windows(2).all(|pair| pair[0] <= pair[1]),
        "{stamps:?}"
    );
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_database_newer_than_the_binary_refuses_and_names_migrate() {
    // Arrange
    let stack = Stack::new().await;
    stack
        .root
        .db
        .admin_exec(&format!(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES ({FUTURE}, 'future', true, '\\x00'::bytea, 0)"
        ))
        .await;
    let before = migrations(&stack).await;

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["UnknownNewer", "sunnycloud migrate"]);
    assert_eq!(migrations(&stack).await, before);
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_applied_migration_refuses_naming_migrate_status() {
    // Arrange: the newest applied migration is recorded with other file content.
    let stack = Stack::new().await;
    stack
        .root
        .db
        .admin_exec(
            "UPDATE _sqlx_migrations SET checksum = '\\x00'::bytea \
             WHERE version = (SELECT max(version) FROM _sqlx_migrations)",
        )
        .await;
    let before = migrations(&stack).await;

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(
        &refused,
        &["different file content", "sunnycloud migrate status"],
    );
    assert_eq!(migrations(&stack).await, before);
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pending_migration_refuses_names_migrate_and_serve_does_not_migrate() {
    // Arrange: the newest migration is not recorded as applied.
    let stack = Stack::new().await;
    stack
        .root
        .db
        .admin_exec(
            "DELETE FROM _sqlx_migrations WHERE version = (SELECT max(version) FROM _sqlx_migrations)",
        )
        .await;
    let before = migrations(&stack).await;

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["pending", "sunnycloud migrate"]);
    assert_eq!(migrations(&stack).await, before);
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_master_key_file_refuses_with_file_missing() {
    // Arrange
    let mut stack = Stack::new().await;
    let absent = stack.root.setup.dir.join("absent.key");
    stack
        .root
        .setup
        .secret("master_key_file", &absent.display().to_string());

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["FileMissing", "master_key_file"]);
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_31_byte_master_key_refuses_with_wrong_length_and_prints_no_key_byte() {
    // Arrange: 31 bytes of a marker no other output contains.
    let mut stack = Stack::new().await;
    let key = stack.root.setup.dir.join("short.key");
    fs::write(&key, [b'Q'; 31]).expect("key file");
    stack
        .root
        .setup
        .secret("master_key_file", &key.display().to_string());

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["WrongLength"]);
    let output = format!("{}{}", refused.exited.stderr_text(), refused.exited.stdout);
    assert!(!output.contains("QQQQ"), "{output}");
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_with_blobs_and_no_keycheck_refuses() {
    // Arrange: a blob file on a volume whose `.keycheck` was never written.
    let stack = Stack::new().await;
    let blob = sunnycloud_blobstore::blob_path(&stack.blob_root(), Uuid::new_v4());
    fs::create_dir_all(blob.parent().expect("blob folder")).expect("blob folder");
    fs::write(&blob, b"sealed bytes").expect("blob file");

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["KeyCheckAbsentButBlobsExist"]);
    assert!(!stack.blob_root().join(".keycheck").exists());
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_data_server_that_has_not_confirmed_the_current_key_refuses_the_start_naming_the_override()
 {
    // Arrange: an enrolled data server that confirmed key 2 only, while this server's current key is 1 (D11).
    let stack = Stack::new().await;
    let data_server = Uuid::new_v4();
    let mut admin = stack.root.db.admin().await;
    sqlx::query(
        "INSERT INTO data_servers (id, name, state, added_at, enrolled_at, token_hash, public_key, \
         confirmed_key_ids, epoch_at_enrol) \
         VALUES ($1, 'fixture', 'enrolled', '2026-12-01 00:00:00+00', '2026-12-01 00:00:00+00', $2, $3, '{2}', 1)",
    )
    .bind(data_server)
    .bind([0x11u8; 32].as_slice())
    .bind([0x22u8; 1216].as_slice())
    .execute(&mut admin)
    .await
    .expect("enrolled data server row");
    admin.close().await.expect("close admin connection");

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(
        &refused,
        &[
            "master key 1 cannot become current",
            &data_server.to_string(),
            "key-gate-override --key-id 1",
        ],
    );
    assert!(
        !refused
            .exited
            .messages()
            .iter()
            .any(|message| message == "serve start: rotation gate"),
        "the gate step passed"
    );
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_epoch_marker_refuses_the_start() {
    // Arrange: the volume's `.epoch` holds no epoch number.
    let stack = Stack::new().await;
    fs::create_dir_all(stack.blob_root()).expect("blob volume");
    fs::write(stack.blob_root().join(".epoch"), b"not an epoch\n").expect("marker file");

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["rotation gate check failed"]);
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_replication_sweep_is_logged_and_the_start_goes_on() {
    // Arrange: this test database loses the sweep function, so the best-effort sweep at start fails.
    let stack = Stack::new().await;
    stack
        .root
        .db
        .admin_exec("ALTER FUNCTION sc_replication.sweep(uuid[]) RENAME TO sweep_gone")
        .await;
    let mut server = stack.spawn();

    // Act
    let ready_after = server.wait_ready(stack.ports.ops, WITHIN);
    server.signal("TERM");
    let exited = server.wait_exit(Duration::from_secs(10));

    // Assert
    assert!(ready_after < WITHIN, "{ready_after:?}");
    assert_eq!(exited.code, Some(0), "{}", exited.stderr_text());
    let warned = json_lines(&exited.stderr).into_iter().any(|line| {
        line["msg"] == "replication sweep at start failed"
            && line["err_code"] == "replication_sweep_failed"
    });
    assert!(warned, "{}", exited.stderr_text());
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_schema_owner_url_refuses_naming_the_role_check() {
    // Arrange
    let mut stack = Stack::new().await;
    let owner = stack
        .root
        .db
        .config()
        .db_migrator_url
        .expect("migrator URL")
        .expose()
        .clone();
    stack.root.setup.secret("db_api_url", &owner);

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["database role check"]);
    let messages = refused.exited.messages();
    assert!(
        !messages
            .iter()
            .any(|message| message == "serve start: database role"),
        "{messages:#?}"
    );
    stack.finish().await;
}

const UPDATE_URL: &str = "https://get.sunnycloud.test/update";

/// AZ-4416: the `update_url` key reaches the version gate. A client below `min_client_version` gets 426 with the
/// minimum and the configured URL before auth; one at the minimum passes the gate to auth (401 without a session);
/// `server-info` advertises the same minimum and the build's version (AZ-4422).
#[tokio::test(flavor = "multi_thread")]
async fn a_minimum_with_an_update_url_starts_and_an_old_client_gets_426_with_that_url() {
    // Arrange
    let mut stack = Stack::new().await;
    stack
        .root
        .setup
        .set("min_client_version", "1.2.0")
        .set("update_url", UPDATE_URL);
    let mut server = stack.spawn();
    server.wait_ready(stack.ports.ops, WITHIN);
    let client = |version: &str| [("X-Sunnycloud-Client", format!("web/{version}"))];

    // Act
    let old = send(stack.ports.public, "GET", ME, &client("1.1.9"), b"");
    let current = send(stack.ports.public, "GET", ME, &client("1.2.0"), b"");
    let info = send(stack.ports.public, "GET", SERVER_INFO, &[], b"");
    server.signal("TERM");
    let exited = server.wait_exit(WITHIN);

    // Assert
    assert_eq!(old.status, 426, "{old:?}");
    let body = old.json();
    assert_eq!(body["code"], "upgrade_required", "{body}");
    assert_eq!(body["min_version"], "1.2.0", "{body}");
    assert_eq!(body["update_url"], UPDATE_URL, "{body}");
    assert_eq!(current.status, 401, "{current:?}");
    assert_eq!(info.json()["min_client_version"], "1.2.0");
    assert_eq!(
        info.json()["version"],
        sunnycloud_server::build_info::VERSION
    );
    assert_eq!(exited.code, Some(0), "{}", exited.stderr_text());
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_minimum_without_an_update_url_refuses_naming_the_key() {
    // Arrange
    let mut stack = Stack::new().await;
    stack.root.setup.set("min_client_version", "1.2.0");

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["update_url", "min_client_version"]);
    stack.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_url_that_is_not_http_refuses_naming_the_key() {
    // Arrange
    let mut stack = Stack::new().await;
    stack
        .root
        .setup
        .set("min_client_version", "1.2.0")
        .set("update_url", "javascript:alert(1)");

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["update_url", "http(s) URL"]);
    stack.finish().await;
}

/// AZ-4417: `doctor` reports a missing CA as a finding, but `serve` still refuses to start without one (its
/// sign-in service builds the provider clients), naming the CA, before any listener accepts.
#[tokio::test(flavor = "multi_thread")]
async fn with_no_ca_loadable_serve_refuses_naming_the_ca() {
    // Arrange: SSL_CERT_FILE replaces the system store with an empty file, so no CA loads.
    let mut stack = Stack::new().await;
    let empty = stack.root.setup.dir.join("empty-ca.pem");
    fs::write(&empty, "").expect("empty CA file");
    stack
        .root
        .setup
        .env
        .insert("SSL_CERT_FILE".to_owned(), empty.display().to_string());

    // Act
    let refused = stack.refused();

    // Assert
    assert_refused(&refused, &["trusts no CA"]);
    stack.finish().await;
}
