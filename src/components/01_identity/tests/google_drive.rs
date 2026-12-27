//! AZ-4722: connecting Google Drive. Real PostgreSQL, the in-process provider as Google, 04's real master keyring.
//! AC-1 the consent URL asks for read-only Drive, offline access and PKCE, and a callback is accepted only from the
//! session and browser that began it; AC-2 the refresh token is sealed at rest and never logged or returned;
//! AC-3 disconnect deletes the token and revokes it once, a failed revoke still deletes it with a warning; AC-4
//! `invalid_grant` gives "reconnect needed".

use crate::support;

use std::collections::HashMap;

use contracts::{
    CallbackParams, DriveAccess, DriveConnectionError, DriveConnectionService,
    DriveConnectionState, PrincipalKind, SealedSecret, SecretSealer,
};
use reqwest::Url;
use support::drive::{
    CALLBACK_URL, GOOGLE_EMAIL, consent, drive_world, drive_world_with, stored_row,
};
use support::logs::LogCapture;
use support::sessions::principal;
use support::sign_in::HOST;
use tracing::Level;
use uuid::Uuid;

const DRIVE_READONLY: &str = "https://www.googleapis.com/auth/drive.readonly";

fn query(url: &str) -> HashMap<String, String> {
    Url::parse(url)
        .expect("authorization url")
        .query_pairs()
        .into_owned()
        .collect()
}

#[tokio::test]
async fn the_consent_url_asks_for_read_only_drive_offline_access_and_pkce() {
    // Arrange
    let world = drive_world().await;

    // Act
    let redirect = world.service.begin(&world.person).await.expect("begin");

    // Assert
    let query = query(&redirect.url);
    let scopes: Vec<&str> = query["scope"].split(' ').collect();
    assert!(scopes.contains(&DRIVE_READONLY), "{scopes:?}");
    assert!(
        scopes
            .iter()
            .all(|scope| !scope.contains("/auth/drive") || *scope == DRIVE_READONLY),
        "no wider Drive scope: {scopes:?}"
    );
    assert!(
        scopes.contains(&"openid") && scopes.contains(&"email"),
        "{scopes:?}"
    );
    assert_eq!(query["access_type"], "offline");
    assert_eq!(query["prompt"], "consent");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["code_challenge"].len(), 43);
    assert_eq!(query["redirect_uri"], CALLBACK_URL);
    assert!(!redirect.browser_binding.0.is_empty());
}

#[tokio::test]
async fn a_callback_is_accepted_only_from_the_session_and_browser_that_began_it() {
    // Arrange
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    let same_person_other_session = principal(
        world.person.account_id,
        Uuid::new_v4(),
        PrincipalKind::Session,
    );
    let other_account = principal(
        Uuid::new_v4(),
        world.person.session_or_device_id,
        PrincipalKind::Session,
    );
    let replay = CallbackParams(callback.0.clone());

    // Act
    let other_session = world
        .service
        .complete(
            &same_person_other_session,
            CallbackParams(callback.0.clone()),
            &binding,
            HOST,
        )
        .await;
    let other_person = world
        .service
        .complete(
            &other_account,
            CallbackParams(callback.0.clone()),
            &binding,
            HOST,
        )
        .await;
    let other_browser = world
        .service
        .complete(
            &world.person,
            CallbackParams(callback.0.clone()),
            &contracts::BrowserBinding("other".to_owned()),
            HOST,
        )
        .await;
    let other_host = world
        .service
        .complete(
            &world.person,
            CallbackParams(callback.0.clone()),
            &binding,
            "evil.test",
        )
        .await;
    let own = world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await;
    let replayed = world
        .service
        .complete(&world.person, replay, &binding, HOST)
        .await;

    // Assert
    for (case, result) in [
        ("another session of the same person", other_session),
        ("another account", other_person),
        ("another browser", other_browser),
        ("a replay", replayed),
    ] {
        assert!(
            matches!(result, Err(DriveConnectionError::UntrustedState)),
            "{case}: {result:?}"
        );
    }
    assert!(
        matches!(other_host, Err(DriveConnectionError::HostMismatch)),
        "{other_host:?}"
    );
    let connection = own.expect("the session that began it connects");
    assert_eq!(connection.google_email, GOOGLE_EMAIL);
    assert_eq!(connection.state, DriveConnectionState::Connected);
    assert!(
        stored_row(&mut world.conn, world.person.account_id)
            .await
            .is_some()
    );
}

#[tokio::test]
async fn a_declined_consent_or_an_unticked_drive_permission_connects_nothing() {
    // Arrange
    let mut world = drive_world().await;
    let (mut declined, declined_binding) = consent(&world, &world.person).await;
    declined.0.retain(|(key, _)| key == "state");
    declined
        .0
        .push(("error".to_owned(), "access_denied".to_owned()));
    world
        .idp
        .behave(|behaviour| behaviour.granted_scope = Some("openid email".to_owned()));
    let (unticked, unticked_binding) = consent(&world, &world.person).await;

    // Act
    let refused = world
        .service
        .complete(&world.person, declined, &declined_binding, HOST)
        .await;
    let narrowed = world
        .service
        .complete(&world.person, unticked, &unticked_binding, HOST)
        .await;

    // Assert
    assert!(
        matches!(refused, Err(DriveConnectionError::Refused)),
        "{refused:?}"
    );
    assert!(
        matches!(narrowed, Err(DriveConnectionError::Refused)),
        "{narrowed:?}"
    );
    assert!(
        stored_row(&mut world.conn, world.person.account_id)
            .await
            .is_none()
    );
}

#[tokio::test]
async fn the_refresh_token_is_sealed_at_rest_and_never_logged_or_returned() {
    // Arrange
    let logs = LogCapture::install();
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    let account = world.person.account_id;

    // Act
    let connection = world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    let refresh_token = world
        .idp
        .live_refresh_tokens()
        .pop()
        .expect("google issued a refresh token");
    let access = world
        .service
        .access_token(account)
        .await
        .expect("access token");
    let status = world.service.status(&world.person).await.expect("status");
    world
        .idp
        .behave(|behaviour| behaviour.revoke_status = Some(503));
    world
        .service
        .disconnect(&world.person)
        .await
        .expect("disconnect");

    // Assert
    let printed = format!("{connection:?} {status:?} {access:?}");
    assert!(!printed.contains(&refresh_token), "{printed}");
    assert!(!printed.contains(access.0.as_str()), "{printed}");
    assert!(
        access.0.starts_with("ya29."),
        "a Google access token is handed out"
    );
    for line in logs.lines() {
        assert!(
            !line.text.contains(&refresh_token),
            "refresh token logged: {}",
            line.text
        );
        assert!(
            !line.text.contains(access.0.as_str()),
            "access token logged: {}",
            line.text
        );
    }
    assert_eq!(world.idp.revocations(), vec![refresh_token]);
    assert!(stored_row(&mut world.conn, account).await.is_none());
}

#[tokio::test]
async fn the_stored_token_is_sealed_under_the_master_key_for_its_own_account() {
    // Arrange
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    let account = world.person.account_id;

    // Act
    world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    let refresh_token = world
        .idp
        .live_refresh_tokens()
        .pop()
        .expect("refresh token");
    let (bytes, master_key_id, state) = stored_row(&mut world.conn, account).await.expect("row");
    let sealed = SealedSecret {
        bytes: bytes.clone(),
        master_key_id,
    };
    let mut own_aad = b"google-drive-refresh-token|".to_vec();
    own_aad.extend_from_slice(account.as_bytes());
    let mut other_aad = b"google-drive-refresh-token|".to_vec();
    other_aad.extend_from_slice(Uuid::new_v4().as_bytes());

    // Assert
    assert!(
        !bytes
            .windows(refresh_token.len())
            .any(|w| w == refresh_token.as_bytes())
    );
    assert_eq!(state, "connected");
    let opened = world
        .keyring
        .open(&own_aad, &sealed)
        .expect("opens for its own account");
    assert_eq!(opened.as_slice(), refresh_token.as_bytes());
    assert!(
        world.keyring.open(&other_aad, &sealed).is_err(),
        "never for another account"
    );
}

#[tokio::test]
async fn disconnect_deletes_the_token_and_revokes_it_once() {
    // Arrange
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    let refresh_token = world
        .idp
        .live_refresh_tokens()
        .pop()
        .expect("refresh token");
    let account = world.person.account_id;

    // Act
    let first = world.service.disconnect(&world.person).await;
    let second = world.service.disconnect(&world.person).await;
    let token_after = world.service.access_token(account).await;
    let status_after = world.service.status(&world.person).await.expect("status");

    // Assert
    assert!(first.is_ok() && second.is_ok());
    assert_eq!(world.idp.revocations(), vec![refresh_token], "revoked once");
    assert!(
        world.idp.live_refresh_tokens().is_empty(),
        "Google no longer accepts it"
    );
    assert!(stored_row(&mut world.conn, account).await.is_none());
    assert!(
        matches!(token_after, Err(DriveConnectionError::NotConnected)),
        "a running job stops: {token_after:?}"
    );
    assert!(status_after.is_none());
}

#[tokio::test]
async fn a_failed_revoke_still_deletes_the_token_and_logs_a_warning() {
    // Arrange
    let logs = LogCapture::install();
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    world
        .idp
        .behave(|behaviour| behaviour.revoke_status = Some(503));

    // Act
    let result = world.service.disconnect(&world.person).await;

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(
        stored_row(&mut world.conn, world.person.account_id)
            .await
            .is_none()
    );
    assert_eq!(world.idp.revocations().len(), 1);
    assert_eq!(
        logs.at(Level::WARN, "deleted but not revoked").len(),
        1,
        "{:?}",
        logs.lines()
    );
}

#[tokio::test]
async fn invalid_grant_marks_the_connection_reconnect_needed() {
    // Arrange
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    let account = world.person.account_id;
    world.idp.forget_refresh_tokens();

    // Act
    let first = world.service.access_token(account).await;
    let token_requests = world.idp.hits("/token");
    let second = world.service.access_token(account).await;
    let status = world
        .service
        .status(&world.person)
        .await
        .expect("status")
        .expect("still connected");

    // Assert
    assert!(
        matches!(first, Err(DriveConnectionError::ReconnectNeeded)),
        "{first:?}"
    );
    assert!(
        matches!(second, Err(DriveConnectionError::ReconnectNeeded)),
        "{second:?}"
    );
    assert_eq!(
        world.idp.hits("/token"),
        token_requests,
        "no second refresh after Google refused"
    );
    assert_eq!(status.state, DriveConnectionState::ReconnectNeeded);
    let (_, _, state) = stored_row(&mut world.conn, account).await.expect("row");
    assert_eq!(state, "reconnect_needed");
}

#[tokio::test]
async fn a_rotated_refresh_token_is_kept_and_a_new_connection_replaces_the_old() {
    // Arrange
    let mut world = drive_world().await;
    world
        .idp
        .behave(|behaviour| behaviour.rotate_refresh_tokens = true);
    let (callback, binding) = consent(&world, &world.person).await;
    world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    let account = world.person.account_id;
    let (first_bytes, _, _) = stored_row(&mut world.conn, account).await.expect("row");

    // Act
    let first = world.service.access_token(account).await;
    let second = world.service.access_token(account).await;
    let (again, again_binding) = consent(&world, &world.person).await;
    let reconnected = world
        .service
        .complete(&world.person, again, &again_binding, HOST)
        .await;
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM google_drive_connections")
        .fetch_one(&mut world.conn)
        .await
        .expect("count");

    // Assert
    assert!(
        first.is_ok() && second.is_ok(),
        "the rotated token is used next time"
    );
    let (rotated_bytes, _, _) = stored_row(&mut world.conn, account).await.expect("row");
    assert_ne!(first_bytes, rotated_bytes);
    assert!(reconnected.is_ok());
    assert_eq!(rows, 1);
}

#[tokio::test]
async fn with_no_client_configured_every_operation_is_feature_off() {
    // Arrange
    let world = drive_world_with(|config| config.google_drive = None).await;

    // Act
    let begin = world.service.begin(&world.person).await;
    let status = world.service.status(&world.person).await;
    let disconnect = world.service.disconnect(&world.person).await;
    let token = world.service.access_token(world.person.account_id).await;

    // Assert
    assert!(matches!(begin, Err(DriveConnectionError::FeatureOff)));
    assert!(matches!(status, Err(DriveConnectionError::FeatureOff)));
    assert!(matches!(disconnect, Err(DriveConnectionError::FeatureOff)));
    assert!(matches!(token, Err(DriveConnectionError::FeatureOff)));
}
