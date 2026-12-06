//! AZ-4538 AC-4: the log lines of a ring seal, install and refusal carry no key material. This binary holds this one
//! test: the capturing subscriber is installed on the test's thread (see `keyring_logs`).

#[allow(dead_code)]
#[path = "../keyring/support.rs"]
mod support;
#[allow(dead_code)]
#[path = "../keyring/transfer_support.rs"]
mod transfer_support;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use contracts::{KeyTransferError, SealedRing};
use sc_observability::{Component, LineSink, LogConfig, LogFormat, subscriber};
use support::{Env, KEY_ONE, KEY_TWO};
use tracing::Level;
use transfer_support::{DataServer, main_server};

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
async fn seal_install_and_refusal_log_no_key_material() {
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
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let ds = DataServer::new(&env, "ds");
    let other = DataServer::new(&env, "other");

    // Act
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal");
    let refused = ds
        .keyring(&env)
        .install_sealed_ring(&sealed, &other.secret, &ds.context())
        .await;
    ds.keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("install");

    // Assert
    assert!(matches!(refused, Err(KeyTransferError::Rejected)));
    let logged = lines.all();
    for message in ["sealed key ring rejected", "sealed key ring installed"] {
        assert!(logged.iter().any(|l| l.contains(message)), "{logged:?}");
    }
    let SealedRing(sealed_bytes) = &sealed;
    let secrets = [
        hex(&KEY_ONE),
        hex(&KEY_TWO),
        hex(ds.secret.0.as_slice()),
        hex(other.secret.0.as_slice()),
        hex(&sealed_bytes[..64]),
    ];
    for line in &logged {
        for secret in &secrets {
            assert!(!line.contains(secret), "{line}");
        }
    }
    drop(main);
    env.finish().await;
}
