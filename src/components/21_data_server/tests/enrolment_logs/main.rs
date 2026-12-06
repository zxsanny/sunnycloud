//! AZ-4511: the log lines and the `Debug` output of adding, joining, refusing, authenticating, rotating and revoking
//! carry no join code, token or public key. This binary holds this one test: the capturing subscriber is installed
//! on the test's thread.

#[allow(dead_code)]
#[path = "../key_delivery/support.rs"]
mod kd;
#[allow(dead_code)]
#[path = "../enrolment/support.rs"]
mod support;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use contracts::{Actor, DataServerAuthenticator, DataServerEnrolment};
use sc_observability::{Component, LineSink, LogConfig, LogFormat, subscriber};
use support::{Env, Main};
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
async fn enrolment_logs_and_debug_output_carry_no_join_code_token_or_key() {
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
    let main = Main::new(&env);
    let public = main.public_key();

    // Act
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), public.clone())
        .await
        .expect("join");
    let refused_join = main
        .enrolment
        .join(added.join_code.expose(), public.clone())
        .await;
    main.enrolment
        .rotate(&Actor::Operator, enrolled.id)
        .await
        .expect("rotate");
    let identity = main
        .auth
        .authenticate(enrolled.token.expose())
        .await
        .expect("authenticate");
    let rotated = identity
        .rotated_token
        .as_ref()
        .expect("rotated")
        .expose()
        .to_owned();
    let refused_auth = main.auth.authenticate(added.join_code.expose()).await;
    main.enrolment
        .revoke(&Actor::Operator, enrolled.id)
        .await
        .expect("revoke");

    // Assert
    let logged = lines.all().join("\n");
    for message in [
        "data server join refused",
        "data server authentication refused",
        "admin_action",
    ] {
        assert!(logged.contains(message), "{message} not logged: {logged}");
    }
    let debug =
        format!("{added:?} {enrolled:?} {identity:?} {refused_join:?} {refused_auth:?} {public:?}");
    for secret in [
        added.join_code.expose(),
        enrolled.token.expose(),
        rotated.as_str(),
        &hex(&public.0[..16]),
    ] {
        assert!(!logged.contains(secret), "secret logged: {logged}");
        assert!(!debug.contains(secret), "secret in Debug: {debug}");
    }
    drop(main);
    env.finish().await;
}
