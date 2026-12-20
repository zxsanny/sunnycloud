//! The Google Drive connection routes (AZ-4722): the start for a session only, with the binding cookie; the state
//! with no token in it; the disconnect; `feature_off`; and Google's callback, which checks the session cookie itself
//! and lands on the import page.

use contracts::{DriveConnection, DriveConnectionError, DriveConnectionState};
use serde_json::json;

use super::support::*;
use crate::auth::support::{
    DEVICE_TOKEN, FAULT_TOKEN, MEMBER_ACCOUNT, MEMBER_SESSION, MEMBER_TOKEN,
};
use crate::harness::SESSION_COOKIE;

const CONNECTION: &str = "/api/v1/imports/google-drive/connection";
const CALLBACK: &str = "/api/v1/imports/google-drive/callback?code=4%2F0A&state=s-1";
const BEGIN: &str = "DriveConnectionService::begin";
const COMPLETE: &str = "DriveConnectionService::complete";
const STATUS: &str = "DriveConnectionService::status";
const DISCONNECT: &str = "DriveConnectionService::disconnect";
const BINDING_COOKIE_LINE: &str =
    "__Host-test-binding=bind-ING_1; Secure; HttpOnly; SameSite=Lax; Path=/";
const GOOGLE_EMAIL: &str = "person@gmail.test";

fn connection(state: DriveConnectionState) -> DriveConnection {
    DriveConnection {
        google_email: GOOGLE_EMAIL.to_owned(),
        state,
        connected_at: WHEN,
    }
}

fn member() -> String {
    format!("{MEMBER_ACCOUNT} {MEMBER_SESSION} Session")
}

async fn callback(stack: &Stack, session: Option<&str>) -> crate::worker::support::Reply {
    let binding = binding_cookie_header("bind-ING_1");
    let cookie = match session {
        Some(session) => format!("{SESSION_COOKIE}={session}; {binding}"),
        None => binding,
    };
    stack
        .call("GET", CALLBACK, &[("cookie", cookie.as_str())], "")
        .await
}

#[tokio::test]
async fn connecting_is_for_a_session_and_answers_googles_url_with_the_binding_cookie() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push(BEGIN, Ok::<_, DriveConnectionError>(redirect_to_provider()));

    // Act
    let by_device = stack.with_token(DEVICE_TOKEN, "POST", CONNECTION, "").await;
    let by_member = stack.as_member("POST", CONNECTION, "").await;

    // Assert
    assert_eq!(by_device.status, 403);
    assert_eq!(by_member.status, 200);
    assert_eq!(
        by_member.json(),
        json!({"authorization_url": "https://idp.test/authorize?state=s1"})
    );
    assert_eq!(by_member.header("set-cookie"), Some(BINDING_COOKIE_LINE));
    assert_eq!(stack.log(BEGIN), [format!("{BEGIN} {}", member())]);
    stack.stop().await;
}

#[tokio::test]
async fn the_state_names_the_google_address_and_never_a_token() {
    // Arrange
    let stack = Stack::start().await;
    for answer in [
        None,
        Some(connection(DriveConnectionState::Connected)),
        Some(connection(DriveConnectionState::ReconnectNeeded)),
    ] {
        stack
            .script
            .push(STATUS, Ok::<_, DriveConnectionError>(answer));
    }

    // Act
    let mut bodies = Vec::new();
    for _ in 0..3 {
        let answer = stack.as_member("GET", CONNECTION, "").await;
        assert_eq!(answer.status, 200);
        bodies.push(answer.json());
    }

    // Assert
    assert_eq!(
        bodies,
        [
            json!({"state": "not_connected", "google_email": null, "connected_at": null}),
            json!({"state": "connected", "google_email": GOOGLE_EMAIL, "connected_at": WHEN_TEXT}),
            json!({"state": "reconnect_needed", "google_email": GOOGLE_EMAIL, "connected_at": WHEN_TEXT}),
        ]
    );
    assert_eq!(stack.log(STATUS).len(), 3);
    stack.stop().await;
}

#[tokio::test]
async fn disconnecting_answers_204_for_the_signed_in_person() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push(DISCONNECT, Ok::<(), DriveConnectionError>(()));

    // Act
    let answer = stack.as_member("DELETE", CONNECTION, "").await;

    // Assert
    assert_eq!(answer.status, 204);
    assert!(answer.body.is_empty());
    assert_eq!(
        stack.log(DISCONNECT),
        [format!("{DISCONNECT} {}", member())]
    );
    stack.stop().await;
}

#[tokio::test]
async fn without_the_google_client_every_route_answers_404_feature_off() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        BEGIN,
        Err::<contracts::AuthorizationRedirect, _>(DriveConnectionError::FeatureOff),
    );
    stack.script.push(
        STATUS,
        Err::<Option<DriveConnection>, _>(DriveConnectionError::FeatureOff),
    );
    stack
        .script
        .push(DISCONNECT, Err::<(), _>(DriveConnectionError::FeatureOff));
    stack.script.push(
        COMPLETE,
        Err::<DriveConnection, _>(DriveConnectionError::FeatureOff),
    );

    // Act
    let answers = [
        stack.as_member("POST", CONNECTION, "").await,
        stack.as_member("GET", CONNECTION, "").await,
        stack.as_member("DELETE", CONNECTION, "").await,
        callback(&stack, Some(MEMBER_TOKEN)).await,
    ];

    // Assert
    for answer in answers {
        assert_eq!(answer.status, 404);
        assert_eq!(answer.code(), "feature_off");
    }
    stack.stop().await;
}

#[tokio::test]
async fn googles_callback_connects_the_account_of_the_session_cookie_and_lands_on_the_import_page()
{
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        COMPLETE,
        Ok::<_, DriveConnectionError>(connection(DriveConnectionState::Connected)),
    );

    // Act
    let answer = callback(&stack, Some(MEMBER_TOKEN)).await;

    // Assert
    assert_eq!(answer.status, 302);
    assert_eq!(
        answer.header("location"),
        Some("/imports/google-drive?connected=1")
    );
    assert!(answer.header("set-cookie").is_none());
    assert_eq!(
        stack.log(COMPLETE),
        [format!(
            "{COMPLETE} {} params=code=4/0A&state=s-1 binding=bind-ING_1 host=sunnycloud.test",
            member()
        )]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_refused_callback_lands_on_the_import_page_with_the_reason() {
    // Arrange
    let stack = Stack::start().await;
    let refusals = [
        DriveConnectionError::UntrustedState,
        DriveConnectionError::Refused,
        DriveConnectionError::ProviderUnavailable,
    ];
    for refusal in refusals {
        stack
            .script
            .push(COMPLETE, Err::<DriveConnection, _>(refusal));
    }

    // Act
    let mut locations = Vec::new();
    for _ in 0..3 {
        let answer = callback(&stack, Some(MEMBER_TOKEN)).await;
        assert_eq!(answer.status, 302);
        locations.push(answer.header("location").map(str::to_owned));
    }

    // Assert
    assert_eq!(
        locations,
        [
            Some("/imports/google-drive?error=invalid_request".to_owned()),
            Some("/imports/google-drive?error=access_denied".to_owned()),
            Some("/imports/google-drive?error=service_unavailable".to_owned()),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_callback_without_a_live_session_reaches_no_port_and_asks_the_page_to_sign_in() {
    // Arrange
    let stack = Stack::start().await;

    // Act
    let no_cookie = callback(&stack, None).await;
    let stale_cookie = callback(&stack, Some("sc_ses_signed_out")).await;
    let broken_check = callback(&stack, Some(FAULT_TOKEN)).await;

    // Assert
    for answer in [&no_cookie, &stale_cookie] {
        assert_eq!(answer.status, 302);
        assert_eq!(
            answer.header("location"),
            Some("/imports/google-drive?error=unauthenticated")
        );
    }
    assert_eq!(
        broken_check.status, 500,
        "a failed check is the port's answer"
    );
    assert!(stack.log(COMPLETE).is_empty());
    stack.stop().await;
}

#[tokio::test]
async fn a_callback_on_another_host_is_a_400() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        COMPLETE,
        Err::<DriveConnection, _>(DriveConnectionError::HostMismatch),
    );

    // Act
    let answer = callback(&stack, Some(MEMBER_TOKEN)).await;

    // Assert
    assert_eq!(answer.status, 400);
    assert_eq!(answer.code(), "invalid_request");
    stack.stop().await;
}
