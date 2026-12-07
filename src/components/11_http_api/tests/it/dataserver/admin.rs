//! The admin data server routes (AZ-4516 item 5, AC-7): admin class only; add, list, rotate, revoke and the key
//! rotation gate, each acting as the signed-in admin.

use std::collections::BTreeSet;

use contracts::{
    Actor, AddedDataServer, DataServerState, DataServerView, EnrolmentError, KeyDeliveryError,
    KeyGate, Principal, PrincipalKind, Role,
};
use sc_clock::Timestamp;
use sc_ids::{RawToken, TokenKind};
use serde_json::json;
use uuid::Uuid;

use super::support::{DATA_SERVER_ID, Stack};
use crate::auth::support::{
    ADMIN_ACCOUNT, ADMIN_SESSION, ADMIN_TOKEN, DEVICE_TOKEN, MEMBER_TOKEN, WORKER_SECRET,
};
use crate::harness::data_servers::DATA_SERVER_TOKEN;

const SERVERS: &str = "/api/v1/admin/data-servers";
const NEWEST_GATE: &str = "/api/v1/admin/master-keys/newest/data-server-gate";
const WHEN: Timestamp = Timestamp::from_unix_micros(1_793_956_272_123_456);

fn view() -> DataServerView {
    DataServerView {
        id: DATA_SERVER_ID,
        name: "garage".to_owned(),
        state: DataServerState::Enrolled,
        added_at: WHEN,
        enrolled_at: Some(WHEN),
        revoked_at: None,
        last_contact_at: None,
        bundle_version: Some(2),
        confirmed_key_ids: vec![0, 1],
        needs_new_enrolment: true,
    }
}

fn gate(overridden: bool) -> KeyGate {
    KeyGate {
        key_id: 3,
        missing: vec![DATA_SERVER_ID],
        overridden,
    }
}

/// The admin's call as a port sees it.
fn as_admin() -> String {
    let principal = Principal {
        account_id: ADMIN_ACCOUNT,
        kind: PrincipalKind::Session,
        session_or_device_id: ADMIN_SESSION,
        role: Role::Admin,
        label: "test".to_owned(),
    };
    format!("{:?}", Actor::Admin(principal))
}

fn operations() -> Vec<(&'static str, String, &'static [u8])> {
    let id = DATA_SERVER_ID;
    vec![
        ("POST", SERVERS.to_owned(), br#"{"name":"garage"}"#),
        ("GET", SERVERS.to_owned(), b""),
        ("POST", format!("{SERVERS}/{id}/token-rotations"), b"{}"),
        ("DELETE", format!("{SERVERS}/{id}"), b""),
        (
            "GET",
            "/api/v1/admin/master-keys/3/data-server-gate".to_owned(),
            b"",
        ),
        ("GET", NEWEST_GATE.to_owned(), b""),
        (
            "PUT",
            "/api/v1/admin/master-keys/3/data-server-gate-override".to_owned(),
            b"{}",
        ),
    ]
}

#[tokio::test]
async fn only_an_admin_session_opens_the_admin_data_server_routes() {
    // Arrange
    let stack = Stack::start().await;
    let credentials = [
        ("no credential", None),
        ("a member session", Some(MEMBER_TOKEN)),
        ("a device token", Some(DEVICE_TOKEN)),
        ("a data server token", Some(DATA_SERVER_TOKEN)),
        ("the worker secret", Some(WORKER_SECRET)),
    ];

    // Act
    let mut answers = Vec::new();
    for (method, path, body) in operations() {
        for (name, token) in credentials {
            let reply = match token {
                Some(token) => stack.as_token(token, method, &path, &[], body).await,
                None => stack.call(method, &path, &[], body).await,
            };
            answers.push((format!("{method} {path} with {name}"), name, reply));
        }
    }

    // Assert
    for (what, name, reply) in &answers {
        let expected = if *name == "a member session" || *name == "a device token" {
            403
        } else {
            401
        };
        assert_eq!(reply.status, expected, "{what}");
    }
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    stack.stop().await;
}

#[tokio::test]
async fn adding_a_data_server_answers_the_join_code_once_and_the_actor_is_the_admin() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerEnrolment::add",
        Ok::<_, EnrolmentError>(AddedDataServer {
            id: DATA_SERVER_ID,
            join_code: RawToken::from_presented(
                TokenKind::DataServerJoinCode,
                "sc_dsj_once".to_owned(),
            ),
            join_code_expires_at: WHEN,
        }),
    );

    // Act
    let reply = stack
        .as_token(ADMIN_TOKEN, "POST", SERVERS, &[], br#"{"name":"garage"}"#)
        .await;

    // Assert
    assert_eq!(reply.status, 200);
    let body = reply.json();
    assert_eq!(body["id"], json!(DATA_SERVER_ID));
    assert_eq!(body["join_code"], "sc_dsj_once");
    assert!(body["join_code_expires_at"].as_str().is_some());
    assert_eq!(
        stack.log(),
        [format!(
            "DataServerEnrolment::add ({}, \"garage\")",
            as_admin()
        )]
    );
    assert!(as_admin().contains(&ADMIN_ACCOUNT.to_string()));
    stack.stop().await;
}

#[tokio::test]
async fn a_name_the_port_refuses_is_422_and_a_body_with_another_member_is_400() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerEnrolment::add",
        Err::<AddedDataServer, _>(EnrolmentError::InvalidName),
    );

    // Act
    let invalid = stack
        .as_token(ADMIN_TOKEN, "POST", SERVERS, &[], br#"{"name":""}"#)
        .await;
    let extra = stack
        .as_token(
            ADMIN_TOKEN,
            "POST",
            SERVERS,
            &[],
            br#"{"name":"a","state":"enrolled"}"#,
        )
        .await;

    // Assert
    assert_eq!(
        (invalid.status, invalid.code()),
        (422, "invalid_name".to_owned())
    );
    assert_eq!(extra.status, 400);
    assert_eq!(stack.log().len(), 1, "only the first reached the port");
    stack.stop().await;
}

#[tokio::test]
async fn the_list_names_each_data_server_with_needs_new_enrolment_and_never_a_token_hash_or_key() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerEnrolment::list",
        Ok::<_, EnrolmentError>(vec![view()]),
    );

    // Act
    let reply = stack.as_token(ADMIN_TOKEN, "GET", SERVERS, &[], b"").await;

    // Assert
    assert_eq!(reply.status, 200);
    let body = reply.json();
    let item = &body["items"][0];
    assert_eq!(item["needs_new_enrolment"], true);
    assert_eq!(item["state"], "enrolled");
    assert_eq!(item["confirmed_key_ids"], json!([0, 1]));
    let members: BTreeSet<&str> = item
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    let expected: BTreeSet<&str> = [
        "id",
        "name",
        "state",
        "added_at",
        "enrolled_at",
        "revoked_at",
        "last_contact_at",
        "bundle_version",
        "confirmed_key_ids",
        "needs_new_enrolment",
    ]
    .into_iter()
    .collect();
    assert_eq!(members, expected);
    stack.stop().await;
}

#[tokio::test]
async fn rotating_and_revoking_are_204_and_an_unknown_data_server_is_the_one_404() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push("DataServerEnrolment::rotate", Ok::<(), EnrolmentError>(()));
    stack
        .script
        .push("DataServerEnrolment::revoke", Ok::<(), EnrolmentError>(()));
    stack.script.push(
        "DataServerEnrolment::revoke",
        Err::<(), _>(EnrolmentError::NotFound),
    );
    let rotation = format!("{SERVERS}/{DATA_SERVER_ID}/token-rotations");
    let one = format!("{SERVERS}/{DATA_SERVER_ID}");
    let unknown = format!("{SERVERS}/{}", Uuid::from_u128(0xEE));

    // Act
    let rotated = stack
        .as_token(ADMIN_TOKEN, "POST", &rotation, &[], b"{}")
        .await;
    let revoked = stack.as_token(ADMIN_TOKEN, "DELETE", &one, &[], b"").await;
    let missing = stack
        .as_token(ADMIN_TOKEN, "DELETE", &unknown, &[], b"")
        .await;
    let bad_id = stack
        .as_token(ADMIN_TOKEN, "DELETE", &format!("{SERVERS}/nope"), &[], b"")
        .await;

    // Assert
    assert_eq!((rotated.status, revoked.status), (204, 204));
    assert_eq!(
        (missing.status, missing.code()),
        (404, "not_found".to_owned())
    );
    assert_eq!(bad_id.status, 400);
    assert_eq!(
        stack.log(),
        [
            format!(
                "DataServerEnrolment::rotate ({}, {DATA_SERVER_ID})",
                as_admin()
            ),
            format!(
                "DataServerEnrolment::revoke ({}, {DATA_SERVER_ID})",
                as_admin()
            ),
            format!(
                "DataServerEnrolment::revoke ({}, {})",
                as_admin(),
                Uuid::from_u128(0xEE)
            ),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_key_gate_is_read_and_overridden_by_key_id() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push("KeyDelivery::gate", Ok::<_, KeyDeliveryError>(gate(false)));
    stack.script.push(
        "KeyDelivery::override_gate",
        Ok::<_, KeyDeliveryError>(gate(true)),
    );
    stack.script.push(
        "KeyDelivery::gate",
        Err::<KeyGate, _>(KeyDeliveryError::NotFound),
    );

    // Act
    let read = stack
        .as_token(
            ADMIN_TOKEN,
            "GET",
            "/api/v1/admin/master-keys/3/data-server-gate",
            &[],
            b"",
        )
        .await;
    let overridden = stack
        .as_token(
            ADMIN_TOKEN,
            "PUT",
            "/api/v1/admin/master-keys/3/data-server-gate-override",
            &[],
            b"{}",
        )
        .await;
    let unknown = stack
        .as_token(
            ADMIN_TOKEN,
            "GET",
            "/api/v1/admin/master-keys/9/data-server-gate",
            &[],
            b"",
        )
        .await;

    // Assert
    assert_eq!(
        read.json(),
        json!({"key_id": 3, "missing": [DATA_SERVER_ID], "overridden": false, "may_become_current": false})
    );
    assert_eq!(overridden.json()["may_become_current"], true);
    assert_eq!(unknown.status, 404);
    assert_eq!(
        stack.log(),
        [
            "KeyDelivery::gate (3)".to_owned(),
            format!("KeyDelivery::override_gate ({}, 3)", as_admin()),
            "KeyDelivery::gate (9)".to_owned(),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_newest_key_gate_is_read_without_naming_a_key_and_never_taken_for_a_key_id() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "KeyDelivery::newest_gate",
        Ok::<_, KeyDeliveryError>(gate(false)),
    );
    stack.script.push(
        "KeyDelivery::newest_gate",
        Err::<KeyGate, _>(KeyDeliveryError::Unexpected("ring not loaded".into())),
    );

    // Act
    let read = stack
        .as_token(ADMIN_TOKEN, "GET", NEWEST_GATE, &[], b"")
        .await;
    let failed = stack
        .as_token(ADMIN_TOKEN, "GET", NEWEST_GATE, &[], b"")
        .await;

    // Assert
    assert_eq!(read.status, 200);
    assert_eq!(
        read.json(),
        json!({"key_id": 3, "missing": [DATA_SERVER_ID], "overridden": false, "may_become_current": false})
    );
    assert_eq!(failed.status, 500);
    assert_eq!(
        stack.log(),
        [
            "KeyDelivery::newest_gate".to_owned(),
            "KeyDelivery::newest_gate".to_owned(),
        ]
    );
    stack.stop().await;
}
