//! Changing an item another user shares with the caller (AZ-4672, `user_shares.md`), and what every route of an open
//! share refuses.

use contracts::{NodeView, SharedScope, TreeServiceError, UserShareError};
use uuid::Uuid;

use super::received_support::*;
use super::support::*;

#[tokio::test]
async fn an_editor_creates_renames_moves_and_deletes_below_the_shared_folder() {
    // Arrange
    let stack = Stack::start().await;
    let item = path(&format!("/nodes/{NODE}"));
    let target = Uuid::from_u128(0xD9);
    for _ in 0..3 {
        open_share(&stack);
    }
    stack
        .script
        .push(CREATE_FOLDER, Ok::<_, TreeServiceError>(node()));
    stack.script.push(UPDATE, Ok::<_, TreeServiceError>(node()));
    stack
        .script
        .push(DELETE_NODE, Ok::<(), TreeServiceError>(()));

    // Act
    let created = stack
        .as_member("POST", &path("/nodes"), &new_folder())
        .await;
    let moved = stack
        .as_member(
            "PATCH",
            &item,
            &format!(r#"{{"name":"Photos","parent_id":"{target}"}}"#),
        )
        .await;
    let deleted = stack
        .as_member("DELETE", &format!("{item}?base_revision={REVISION}"), "")
        .await;

    // Assert
    assert_eq!(
        (created.status, moved.status, deleted.status),
        (201, 200, 204)
    );
    assert_eq!(created.json()["node_id"], NODE.to_string());
    assert_eq!(moved.json(), created.json());
    assert_eq!(
        stack.log("SharedTree"),
        [
            in_share(CREATE_FOLDER, &format!("({NODE}, \"Photos\")")),
            in_share(
                UPDATE,
                &format!("({NODE}, Some(\"Photos\"), Some({target}))")
            ),
            in_share(DELETE_NODE, &format!("({NODE}, Some({REVISION}))")),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_refused_change_is_403_and_an_ended_share_is_404() {
    // Arrange
    let stack = Stack::start().await;

    for (method, route, body, key) in changes() {
        open_share(&stack);
        if key == DELETE_NODE {
            stack
                .script
                .push(key, Err::<(), _>(TreeServiceError::Forbidden));
        } else {
            stack
                .script
                .push(key, Err::<NodeView, _>(TreeServiceError::Forbidden));
        }

        // Act
        let viewer = stack.as_member(method, &route, &body).await;
        stack
            .script
            .push(OPEN_SHARE, Err::<SharedScope, _>(UserShareError::NotFound));
        let ended = stack.as_member(method, &route, &body).await;

        // Assert
        assert_eq!(
            (viewer.status, viewer.code().as_str()),
            (403, "forbidden"),
            "{method}"
        );
        assert_eq!(
            (ended.status, ended.code().as_str()),
            (404, "not_found"),
            "{method}"
        );
    }
    assert_eq!(stack.log("SharedTree").len(), changes().len());
    stack.stop().await;
}

#[tokio::test]
async fn a_device_token_gets_403_from_every_route_and_reaches_no_service() {
    // Arrange
    let stack = Stack::start().await;

    let routes = reads()
        .map(|(method, route, _)| (method, route, String::new()))
        .into_iter()
        .chain(changes().map(|(method, route, body, _)| (method, route, body)));
    for (method, route, body) in routes {
        // Act
        let answer = stack.as_device(method, &route, &body).await;

        // Assert
        assert_eq!(answer.status, 403, "{method} {route}");
    }
    assert_eq!(stack.order(), Vec::<String>::new());
    stack.stop().await;
}

#[tokio::test]
async fn a_malformed_request_is_400_and_reaches_no_service() {
    // Arrange
    let stack = Stack::start().await;
    let node = path(&format!("/nodes/{NODE}"));
    let requests = [
        ("GET", path("/nodes/7"), ""),
        ("GET", path("/nodes/7/content"), ""),
        ("GET", path("/revisions/7/content"), ""),
        ("GET", format!("{node}/children?limit=x"), ""),
        ("GET", format!("{node}/thumbnail?size=large"), ""),
        ("GET", format!("/api/v1/received-shares/7/nodes/{NODE}"), ""),
        ("POST", path("/nodes"), r#"{"name":"Photos"}"#),
        ("PATCH", node.clone(), r#"{"parent_id":"7"}"#),
        ("DELETE", format!("{node}?base_revision=7"), ""),
    ];

    for (method, route, body) in requests {
        // Act
        let answer = stack.as_member(method, &route, body).await;

        // Assert
        assert_eq!(
            (answer.status, answer.code().as_str()),
            (400, "invalid_request"),
            "{method} {route} {body}"
        );
    }
    assert_eq!(stack.order(), Vec::<String>::new());
    stack.stop().await;
}
