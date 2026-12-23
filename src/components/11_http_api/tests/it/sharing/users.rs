//! Sharing with users over HTTP (AZ-4671, `user_shares.md`): each route for the account of the session, refused for
//! a device token, and each refusal of 06 under its status and code.

use contracts::{
    NodeKind, NodeState, NodeView, PeopleError, Person, ReceivedShare, ShareEmail, ShareMember,
    ShareRole, ThumbState, UserShareError,
};
use sc_clock::Timestamp;
use serde_json::json;
use uuid::Uuid;

use super::support::*;
use crate::auth::support::MEMBER_ACCOUNT;

const FIND: &str = "PeopleDirectory::find";
const MEMBERS: &str = "UserShareService::list";
const GRANT: &str = "UserShareService::grant";
const END: &str = "UserShareService::end";
const RECEIVED: &str = "UserShareService::received";
const LEAVE: &str = "UserShareService::leave";

const PERSON: Uuid = Uuid::from_u128(0xF7);
const SHARE: Uuid = Uuid::from_u128(0xF8);
const WHEN: Timestamp = Timestamp::from_unix_micros(1_793_956_272_123_456);
const WHEN_TEXT: &str = "2026-11-06T09:11:12.123456Z";
const EDITOR: &str = r#"{"role":"editor"}"#;

fn member_path() -> String {
    format!("/api/v1/nodes/{NODE}/members/{PERSON}")
}

fn ok() -> Result<(), UserShareError> {
    Ok(())
}

fn received() -> ReceivedShare {
    ReceivedShare {
        share_id: SHARE,
        owner_id: PERSON,
        owner_name: "Olena".to_owned(),
        role: ShareRole::Viewer,
        created_at: WHEN,
        item: NodeView {
            id: NODE,
            parent_id: None,
            kind: NodeKind::Folder,
            name: "Trip".to_owned(),
            state: NodeState::Live,
            current_revision_id: None,
            size: None,
            content_hash: None,
            media_type: None,
            client_mtime: None,
            created_at: WHEN,
            updated_at: WHEN,
            seq: 7,
            thumb_state: ThumbState::None,
            vault: false,
        },
    }
}

/// Every route of this file, with a body where it takes one.
fn routes() -> [(&'static str, String, &'static str); 6] {
    [
        ("GET", "/api/v1/people?name=ol".to_owned(), ""),
        ("GET", format!("/api/v1/nodes/{NODE}/members"), ""),
        ("PUT", member_path(), EDITOR),
        ("DELETE", member_path(), ""),
        ("GET", "/api/v1/received-shares".to_owned(), ""),
        ("DELETE", format!("/api/v1/received-shares/{SHARE}"), ""),
    ]
}

#[tokio::test]
async fn an_owner_finds_a_person_shares_an_item_sees_who_has_it_and_stops() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        FIND,
        Ok::<_, PeopleError>(vec![Person {
            id: PERSON,
            name: "Olena".to_owned(),
            active: true,
            joined_at: Some(WHEN),
        }]),
    );
    stack
        .script
        .push(GRANT, Ok::<_, UserShareError>(ShareEmail::Sent));
    stack
        .script
        .push(GRANT, Ok::<_, UserShareError>(ShareEmail::NotDue));
    stack.script.push(
        MEMBERS,
        Ok::<_, UserShareError>(vec![ShareMember {
            member_id: PERSON,
            name: "Olena".to_owned(),
            joined_at: None,
            role: ShareRole::Editor,
            created_at: WHEN,
        }]),
    );
    stack.script.push(END, ok());
    let members = format!("/api/v1/nodes/{NODE}/members");

    // Act
    let found = stack
        .as_member("GET", "/api/v1/people?name=Ol%C3%A9%20x", "")
        .await;
    let view = stack
        .as_member("PUT", &member_path(), r#"{"role":"viewer"}"#)
        .await;
    let edit = stack.as_member("PUT", &member_path(), EDITOR).await;
    let list = stack.as_member("GET", &members, "").await;
    let end = stack.as_member("DELETE", &member_path(), "").await;

    // Assert
    assert_eq!(found.status, 200);
    assert_eq!(
        found.json(),
        json!({"items": [{"id": PERSON, "name": "Olena", "joined_at": WHEN_TEXT}]})
    );
    assert_eq!((view.status, edit.status, end.status), (200, 200, 204));
    assert_eq!(
        (view.json(), edit.json()),
        (json!({"emailed": true}), json!({"emailed": null}))
    );
    assert_eq!(
        (list.status, list.json()),
        (
            200,
            json!({"items": [
                {
                    "member_id": PERSON, "name": "Olena", "joined_at": null, "role": "editor",
                    "created_at": WHEN_TEXT
                }
            ]})
        )
    );
    assert_eq!(
        stack.log(""),
        [
            format!("{FIND} ({MEMBER_ACCOUNT}, \"Olé x\")"),
            format!("{GRANT} ({MEMBER_ACCOUNT}, {NODE}, {PERSON}, Viewer)"),
            format!("{GRANT} ({MEMBER_ACCOUNT}, {NODE}, {PERSON}, Editor)"),
            format!("{MEMBERS} ({MEMBER_ACCOUNT}, {NODE})"),
            format!("{END} ({MEMBER_ACCOUNT}, {NODE}, {PERSON})"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_member_sees_the_items_shared_with_them_and_gives_one_up() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push(RECEIVED, Ok::<_, UserShareError>(vec![received()]));
    stack.script.push(LEAVE, ok());

    // Act
    let list = stack.as_member("GET", "/api/v1/received-shares", "").await;
    let leave = stack
        .as_member("DELETE", &format!("/api/v1/received-shares/{SHARE}"), "")
        .await;

    // Assert
    assert_eq!(list.status, 200);
    let item = &list.json()["items"][0];
    assert_eq!(item["share_id"], SHARE.to_string());
    assert_eq!(item["owner_id"], PERSON.to_string());
    assert_eq!(item["owner_name"], "Olena");
    assert_eq!(item["role"], "viewer");
    assert_eq!(item["created_at"], WHEN_TEXT);
    assert_eq!(item["item"]["node_id"], NODE.to_string());
    assert_eq!(item["item"]["name"], "Trip");
    assert_eq!(item["item"]["parent_id"], serde_json::Value::Null);
    assert_eq!(leave.status, 204);
    assert_eq!(
        stack.log(""),
        [
            format!("{RECEIVED} ({MEMBER_ACCOUNT},)"),
            format!("{LEAVE} ({MEMBER_ACCOUNT}, {SHARE})"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_device_token_gets_403_from_every_route_and_reaches_no_service() {
    // Arrange
    let stack = Stack::start().await;

    for (method, path, body) in routes() {
        // Act
        let answer = stack.as_device(method, &path, body).await;

        // Assert
        assert_eq!(
            (answer.status, answer.code().as_str()),
            (403, "forbidden"),
            "{method} {path}"
        );
    }
    assert_eq!(stack.order(), Vec::<String>::new());
    stack.stop().await;
}

#[tokio::test]
async fn each_refusal_of_a_grant_has_the_status_and_code_of_the_contract() {
    // Arrange
    let refusals = [
        (UserShareError::TargetNotFound, 404, "not_found"),
        (UserShareError::MemberNotFound, 404, "not_found"),
        (
            UserShareError::TargetNotShareable,
            422,
            "target_not_shareable",
        ),
    ];
    let stack = Stack::start().await;

    for (refusal, status, code) in refusals {
        let name = format!("{refusal:?}");
        stack
            .script
            .push(GRANT, Err::<ShareEmail, UserShareError>(refusal));

        // Act
        let answer = stack.as_member("PUT", &member_path(), EDITOR).await;

        // Assert
        assert_eq!(
            (answer.status, answer.code().as_str()),
            (status, code),
            "{name}"
        );
    }
    stack.stop().await;
}

#[tokio::test]
async fn a_malformed_request_is_400_and_reaches_no_service() {
    // Arrange
    let stack = Stack::start().await;
    let good = member_path();
    let requests = [
        ("PUT", good.as_str(), ""),
        ("PUT", good.as_str(), "{}"),
        ("PUT", good.as_str(), r#"{"role":"owner"}"#),
        ("PUT", good.as_str(), r#"{"role":"editor","node_id":"7"}"#),
        ("PUT", "/api/v1/nodes/7/members/7", EDITOR),
        ("DELETE", "/api/v1/received-shares/7", ""),
        ("GET", "/api/v1/people?name=%00", ""),
        ("GET", "/api/v1/people?name=%FF", ""),
    ];

    for (method, path, body) in requests {
        // Act
        let answer = stack.as_member(method, path, body).await;

        // Assert
        assert_eq!(
            (answer.status, answer.code().as_str()),
            (400, "invalid_request"),
            "{method} {path} {body}"
        );
    }
    assert_eq!(stack.order(), Vec::<String>::new());
    stack.stop().await;
}
