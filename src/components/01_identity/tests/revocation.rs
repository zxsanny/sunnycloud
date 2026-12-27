//! AC-3 (IT-01-2): a revocation is seen by `revalidate` within `session_cache_ttl` plus 50 ms, and
//! `authenticate` then fails. Time is the manual clock, advanced 20 ms per poll; the revocation is a fixture
//! write on the schema owner's connection.

use crate::support;

use std::time::Duration;

use contracts::{
    Authenticator, AuthenticatorError, Principal, PrincipalKind, PrincipalRevalidator, Role,
};
use sqlx::{Connection, PgConnection};
use support::auth::{FAR_FUTURE, authenticator, device, session};
use support::fixtures;
use support::{Harness, START};
use uuid::Uuid;

const POLL: Duration = Duration::from_millis(20);
const MARGIN: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug)]
enum Path {
    SessionRevoked,
    DeviceRevoked,
    AccountDisabled,
    AccountDeleting,
}

async fn revoke(conn: &mut PgConnection, path: Path, principal: &Principal) {
    let at = START.as_unix_micros();
    match path {
        Path::SessionRevoked => {
            fixtures::revoke_session(conn, principal.session_or_device_id, at).await;
        }
        Path::DeviceRevoked => {
            fixtures::revoke_device(conn, principal.session_or_device_id, at).await;
        }
        Path::AccountDisabled => {
            fixtures::set_account_state(conn, principal.account_id, "disabled").await;
        }
        Path::AccountDeleting => {
            fixtures::set_account_state(conn, principal.account_id, "deleting").await;
        }
    }
}

/// One principal per path (its own account, session and device token), revoked on the shared world; the credential
/// kind is the one the old test of that path presented.
async fn flips_within_the_bound(
    harness: &Harness,
    conn: &mut PgConnection,
    authenticator: &(impl Authenticator + PrincipalRevalidator),
    path: Path,
    device_credential: bool,
) {
    // Arrange
    let ttl = harness.config.session_cache_ttl;
    let at = START.as_unix_micros();
    let account = Uuid::new_v4();
    let (session_token, device_token) = (format!("s-{path:?}"), format!("d-{path:?}"));
    fixtures::account(conn, account, at).await;
    fixtures::live_session(conn, account, &session_token, "browser", FAR_FUTURE, at).await;
    fixtures::named_device(conn, account, &device_token, "laptop", at).await;
    let credential = || {
        if device_credential {
            device(&device_token)
        } else {
            session(&session_token)
        }
    };
    let principal = authenticator
        .authenticate(credential())
        .await
        .expect("live");
    let before = authenticator
        .revalidate(&principal)
        .await
        .expect("revalidate");

    // Act
    revoke(conn, path, &principal).await;
    let mut waited = Duration::ZERO;
    while authenticator
        .revalidate(&principal)
        .await
        .expect("revalidate")
    {
        harness.clock.tick(POLL);
        waited += POLL;
        assert!(
            waited <= ttl + MARGIN,
            "{path:?}: still valid after {waited:?}"
        );
    }
    let after = authenticator.authenticate(credential()).await;

    // Assert
    assert!(before, "{path:?}");
    assert!(
        matches!(after, Err(AuthenticatorError::Unauthenticated)),
        "{path:?}: {after:?}"
    );
}

/// The four old tests `revoked_session_is_seen_within_the_cache_ttl`, `revoked_device_token_is_seen_within_the_cache_ttl`,
/// `disabled_account_is_seen_within_the_cache_ttl`, `deleting_account_is_seen_within_the_cache_ttl` and
/// `revalidate_is_false_for_a_credential_whose_row_is_gone`: each path is one step on its own account, the
/// failure message names the path (`{path:?}`) or the gone-row step.
#[tokio::test]
async fn a_revocation_is_seen_within_the_cache_ttl_on_every_path_and_a_gone_row_is_not_alive() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let authenticator = authenticator(&harness);

    // Act and Assert
    for (path, device_credential) in [
        (Path::SessionRevoked, false),
        (Path::DeviceRevoked, true),
        (Path::AccountDisabled, false),
        (Path::AccountDeleting, true),
    ] {
        flips_within_the_bound(&harness, &mut conn, &authenticator, path, device_credential).await;
    }
    let unknown = Principal {
        account_id: Uuid::new_v4(),
        kind: PrincipalKind::Session,
        session_or_device_id: Uuid::new_v4(),
        role: Role::User,
        label: "gone".to_owned(),
    };
    let alive = authenticator
        .revalidate(&unknown)
        .await
        .expect("revalidate");
    assert!(
        !alive,
        "revalidate_is_false_for_a_credential_whose_row_is_gone"
    );
    conn.close().await.expect("close fixture connection");
    drop(authenticator);
    assert_eq!(harness.finish().await, 0, "leaked connections");
}
