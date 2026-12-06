//! AC-1 and AC-2 of AZ-4516: the data server class takes one credential, its own token, and answers every other
//! one with the same 403 before any body byte or port call; and its token opens no other class.

use std::time::Duration;

use super::support::{BLOB, DATA_SERVER_ID, FAULT_TOKEN, Stack};
use crate::auth::support::{ADMIN_TOKEN, DEVICE_TOKEN, MEMBER_TOKEN, WORKER_SECRET};
use crate::harness::SESSION_COOKIE;
use crate::harness::data_servers::DATA_SERVER_TOKEN;
use crate::limits::support::{Raw, body_of, status_of};

/// Every data server operation as (method, path, a body that would be valid).
fn operations() -> Vec<(&'static str, String, &'static [u8])> {
    vec![
        ("GET", "/api/v1/data-server/key-bundles/current".into(), b""),
        (
            "PUT",
            "/api/v1/data-server/key-bundles/3/confirmation".into(),
            br#"{"key_ids":[0]}"#,
        ),
        ("GET", "/api/v1/data-server/wanted-blobs".into(), b""),
        (
            "GET",
            format!("/api/v1/data-server/stored-blobs/{BLOB}"),
            b"",
        ),
        ("GET", "/api/v1/data-server/repair-needs".into(), b""),
        (
            "PUT",
            format!("/api/v1/data-server/repair-offers/{BLOB}/pieces/0?stored_len=3"),
            b"abc",
        ),
    ]
}

#[tokio::test]
async fn every_credential_but_a_live_data_server_token_gets_the_same_403_on_every_route_and_no_port_runs()
 {
    // Arrange
    let stack = Stack::start().await;
    let bearer = |token: &str| format!("Bearer {token}");
    let cookie = format!("{SESSION_COOKIE}={MEMBER_TOKEN}");
    let credentials: Vec<(&str, Vec<(&str, String)>)> = vec![
        ("no credential", vec![]),
        (
            "a join code",
            vec![("authorization", bearer("sc_dsj_join-code"))],
        ),
        ("a session cookie", vec![("cookie", cookie)]),
        (
            "a session bearer",
            vec![("authorization", bearer(MEMBER_TOKEN))],
        ),
        (
            "an admin bearer",
            vec![("authorization", bearer(ADMIN_TOKEN))],
        ),
        (
            "a device token",
            vec![("authorization", bearer(DEVICE_TOKEN))],
        ),
        (
            "the worker secret",
            vec![("authorization", bearer(WORKER_SECRET))],
        ),
        (
            "a rotated-out token",
            vec![("authorization", bearer("sc_dsv_rotated-out"))],
        ),
        (
            "a revoked token",
            vec![("authorization", bearer("sc_dsv_revoked"))],
        ),
    ];

    // Act
    let mut answers = Vec::new();
    for (method, path, body) in operations() {
        for (name, headers) in &credentials {
            let headers: Vec<(&str, &str)> = headers
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            let reply = stack.call(method, &path, &headers, body).await;
            answers.push((format!("{method} {path} with {name}"), reply));
        }
    }

    // Assert
    let first = answers[0].1.problem();
    assert_eq!(first["code"], "forbidden");
    for (what, reply) in &answers {
        assert_eq!(reply.status, 403, "{what}");
        assert_eq!(&reply.problem(), &first, "{what}");
        assert!(reply.header("sunnycloud-rotated-token").is_none(), "{what}");
    }
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    assert!(stack.member_auth.calls().is_empty(), "01 is never asked");
    assert!(stack.worker_auth.calls().is_empty(), "08 is never asked");
    assert_eq!(stack.data_server_auth.calls().len(), answers.len());
    stack.stop().await;
}

#[tokio::test]
async fn the_data_server_port_gets_only_the_authorization_bearer_and_never_a_cookie() {
    // Arrange
    let stack = Stack::start().await;
    let path = "/api/v1/data-server/wanted-blobs";
    let cookie = format!("{SESSION_COOKIE}={DATA_SERVER_TOKEN}");
    let bearer = format!("Bearer {DATA_SERVER_TOKEN}");

    // Act
    stack.call("GET", path, &[], b"").await;
    stack
        .call("GET", path, &[("cookie", cookie.as_str())], b"")
        .await;
    stack
        .call(
            "GET",
            path,
            &[
                ("authorization", bearer.as_str()),
                ("cookie", cookie.as_str()),
            ],
            b"",
        )
        .await;

    // Assert
    assert_eq!(stack.data_server_auth.calls(), ["", "", DATA_SERVER_TOKEN]);
    stack.stop().await;
}

#[tokio::test]
async fn a_data_server_token_opens_no_user_admin_or_worker_route() {
    // Arrange
    let stack = Stack::start().await;
    let bearer = format!("Bearer {DATA_SERVER_TOKEN}");
    let headers = [("authorization", bearer.as_str())];

    // Act
    let session_route = stack
        .call("GET", "/api/v1/accounts/me", &headers, b"")
        .await;
    let device_route = stack.call("GET", "/api/v1/devices", &headers, b"").await;
    let admin_route = stack
        .call("GET", "/api/v1/admin/users", &headers, b"")
        .await;
    let data_server_admin = stack
        .call("GET", "/api/v1/admin/data-servers", &headers, b"")
        .await;
    let worker_route = crate::worker::support::send(
        stack.internal,
        "POST",
        "/api/v1/worker-jobs/claims",
        &[("authorization", bearer.as_str()), ("x-worker-id", "w")],
        br#"{"lane":"image"}"#,
    )
    .await;

    // Assert
    for reply in [
        &session_route,
        &device_route,
        &admin_route,
        &data_server_admin,
    ] {
        assert_eq!(reply.status, 401);
    }
    assert_eq!(worker_route.status, 403);
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    assert!(stack.data_server_auth.calls().is_empty());
    assert_eq!(stack.worker_auth.calls(), [DATA_SERVER_TOKEN]);
    stack.stop().await;
}

#[tokio::test]
async fn the_data_server_comes_from_the_token_and_never_from_the_path_query_or_headers() {
    // Arrange
    let stack = Stack::start().await;
    let other = uuid::Uuid::from_u128(0xBAD);
    stack.script.push(
        "CopySource::wanted",
        Ok::<_, contracts::CopySourceError>(contracts::WantedPage {
            items: Vec::new(),
            next: None,
        }),
    );
    let path = format!("/api/v1/data-server/wanted-blobs?data_server_id={other}&limit=7");
    let named = other.to_string();

    // Act
    let reply = stack
        .as_data_server("GET", &path, &[("x-data-server-id", named.as_str())], b"")
        .await;

    // Assert
    assert_eq!(reply.status, 200);
    assert_eq!(
        stack.log(),
        [format!("CopySource::wanted ({DATA_SERVER_ID}, None, 7)")]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_refused_piece_put_is_answered_without_reading_the_body() {
    // Arrange
    let stack = Stack::start().await;
    let path = format!("/api/v1/data-server/repair-offers/{BLOB}/pieces/0?stored_len=67108864");
    let extra = "authorization: Bearer sc_dsv_revoked\r\n";
    let mut raw = Raw::connect(stack.public).await;

    // Act
    raw.send(&Raw::head(
        "PUT",
        &path,
        "content-length: 67108864\r\n",
        extra,
    ))
    .await;
    let answer = raw.finish(Duration::from_secs(5)).await;

    // Assert
    assert_eq!(status_of(&answer), Some(403));
    assert_eq!(body_of(&answer)["code"], "forbidden");
    assert!(stack.ports_untouched());
    stack.stop().await;
}

#[tokio::test]
async fn a_failing_token_check_is_an_opaque_500_that_names_nothing() {
    // Arrange
    let stack = Stack::start().await;

    // Act
    let reply = stack
        .as_token(
            FAULT_TOKEN,
            "GET",
            "/api/v1/data-server/wanted-blobs",
            &[],
            b"",
        )
        .await;

    // Assert
    assert_eq!(reply.status, 500);
    assert_eq!(reply.code(), "internal");
    let text = String::from_utf8_lossy(&reply.body).into_owned();
    assert!(!text.contains("/var/lib"), "{text}");
    assert!(stack.ports_untouched());
    stack.stop().await;
}
