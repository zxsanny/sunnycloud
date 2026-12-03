//! AC-1 of AZ-4236: the mobile code exchange and the refresh answers are decoded in the server's shape
//! `{access_token, refresh_token, expires_in}` and the old shape is a protocol violation.

mod auth_support;
mod connect_support;
mod request_support;
mod support;

use std::time::Duration;

use auth_support::{SpyCredentials, connected_as};
use serde_json::json;
use support::{Answer, Route, Script};
use sync_core::{SyncApi, SyncError};
use sync_core_proto::SessionTokens;

fn violation() -> SyncError {
    SyncError::ProtocolViolation {
        detail: "malformed response body",
    }
}

#[tokio::test]
async fn the_exchange_decodes_the_server_answer_and_refuses_the_old_shape() {
    // Arrange
    let server = json!({ "access_token": "A", "refresh_token": "R", "expires_in": 900 });
    let old = json!({ "access": "A", "refresh": "R", "expires_in": 900 });
    let script = Script::new()
        .on(Route::MobileCodeExchange, Answer::json(200, &server))
        .on(Route::MobileCodeExchange, Answer::json(200, &old));
    let (api, _fixture) = connected_as(script, SpyCredentials::session(Duration::ZERO)).await;

    // Act
    let current = api.exchange_mobile_code("code", "verifier").await;
    let outdated = api.exchange_mobile_code("code", "verifier").await;

    // Assert
    assert_eq!(
        current,
        Ok(SessionTokens {
            access_token: "A".to_owned(),
            refresh_token: "R".to_owned(),
            expires_in: 900,
        })
    );
    assert_eq!(outdated, Err(violation()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refresh_answer_in_the_old_shape_is_a_protocol_violation_and_nothing_is_stored() {
    // Arrange
    let old = json!({ "access": "A", "refresh": "R", "expires_in": 900 });
    let credentials = SpyCredentials::session(Duration::ZERO);
    let script = Script::new().always(Route::RefreshTokens, Answer::json(200, &old));
    let (api, _fixture) = connected_as(script, credentials.clone()).await;

    // Act
    let refreshed = api.refresh().await;

    // Assert
    assert_eq!(refreshed, Err(violation()));
    assert!(credentials.persisted().is_empty());
}
