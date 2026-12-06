//! AZ-4540: the log lines of a seal, an install, a refusal, a confirmation, the password switch and an override carry
//! no key, password, verifier or sealed bytes.
//! This binary holds this one test: the capturing subscriber is installed on the test's thread.

#[allow(dead_code)]
#[path = "../key_delivery/support.rs"]
mod support;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use contracts::{Actor, DataServerRunError, KeyDelivery};
use sc_observability::{Component, LineSink, LogConfig, LogFormat, subscriber};
use support::{DataServer, Env, KEY_ONE, KEY_TWO};
use tracing::Level;

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    fn all(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl LineSink for Lines {
    fn write_line(&self, line: &str) -> io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn seal_install_refusal_and_override_log_no_secret() {
    // Arrange
    let env = Env::new().await;
    let lines = Lines::default();
    let (capture, _) = subscriber(
        LogConfig {
            format: LogFormat::Json,
            level: Level::DEBUG,
            component: Component::Api,
        },
        sc_testdb::clock_at_start(),
        Arc::new(lines.clone()),
    );
    let _guard = tracing::subscriber::set_default(capture);
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let (ds, other) = (DataServer::new(&env, "ds"), DataServer::new(&env, "other"));
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;

    // Act
    let bundle = delivery.sealed_bundle(id).await.expect("seal");
    let refused = ds.receiver(&env, id, &other.secret).receive(&bundle).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    let received = receiver.receive(&bundle).await.expect("install");
    let password = ds
        .state_file(id, "replication_password.pending")
        .expect("password pending");
    let answer = delivery
        .confirm(id, received.version, &received.key_ids)
        .await
        .expect("confirm");
    receiver
        .confirmed(received.version, answer)
        .await
        .expect("switch");
    delivery
        .override_gate(&Actor::Operator, 2)
        .await
        .expect("override");

    // Assert
    assert!(matches!(refused, Err(DataServerRunError::BundleRejected)));
    let logged = lines.all().join("\n");
    for message in [
        "key bundle rejected",
        "key bundle installed",
        "admin_action",
    ] {
        assert!(logged.contains(message), "{message} not logged: {logged}");
    }
    for secret in [
        hex(&KEY_ONE),
        hex(&KEY_TWO),
        hex(&bundle.sealed[..16]),
        password,
        replication.applied()[0].1.clone(),
    ] {
        assert!(!logged.contains(&secret), "secret logged: {logged}");
    }
    assert!(!logged.contains("[17, 17"), "key bytes logged: {logged}");
    drop((delivery, receiver));
    env.finish().await;
}
