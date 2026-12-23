//! One credential opens these routes, and it opens no other.

use sunnycloud_http_api::registry::{AuthClass, ListenerKind, production_routes};

use super::support::{BLOB, Stack, operations};
use crate::auth::support::{ADMIN_TOKEN, DEVICE_TOKEN, MEMBER_TOKEN, WORKER_SECRET};
use crate::harness::data_servers::DATA_SERVER_TOKEN;
use crate::harness::storage_machines::{MACHINE_TOKEN, REMOVED_TOKEN};

#[test]
fn the_class_overlaps_no_other_and_has_a_tree_of_its_own() {
    // Arrange
    let class = AuthClass::StorageMachine;
    let others = AuthClass::ALL
        .into_iter()
        .filter(|other| !matches!(other, AuthClass::StorageMachine | AuthClass::Public));

    // Act
    let overlaps: Vec<AuthClass> = others
        .filter(|other| other.loosens(class) || class.loosens(*other))
        .collect();
    let (own, rest): (Vec<_>, Vec<_>) = production_routes()
        .into_iter()
        .map(|route| route.spec)
        .partition(|spec| spec.auth == class);

    // Assert
    assert_eq!(overlaps, []);
    assert_eq!(own.len(), operations().len());
    let tree = "/api/v1/storage-machine/";
    assert!(own.iter().all(|spec| spec.path.starts_with(tree)));
    assert!(own.iter().all(|spec| spec.listener == ListenerKind::Public));
    assert!(!rest.iter().any(|spec| spec.path.starts_with(tree)));
}

#[tokio::test]
async fn every_other_credential_gets_the_same_403_and_reaches_no_port() {
    // Arrange
    let stack = Stack::start().await;
    let tokens = [
        "",
        "sc_smj_join-code",
        MEMBER_TOKEN,
        ADMIN_TOKEN,
        DEVICE_TOKEN,
        WORKER_SECRET,
        DATA_SERVER_TOKEN,
    ];

    // Act
    let mut answers = Vec::new();
    for (method, path, body) in operations() {
        for token in tokens {
            answers.push(stack.as_token(token, method, &path, body).await);
        }
    }

    // Assert
    let first = answers[0].problem();
    assert_eq!(first["code"], "forbidden");
    for reply in &answers {
        assert_eq!(reply.status, 403);
        assert_eq!(reply.problem(), first);
    }
    assert!(stack.script.log().is_empty(), "{:?}", stack.script.log());
    stack.stop().await;
}

#[tokio::test]
async fn a_computers_token_opens_no_route_of_people_administrators_or_data_servers() {
    // Arrange
    let stack = Stack::start().await;
    let paths = [
        "/api/v1/accounts/me",
        "/api/v1/storage-machines",
        "/api/v1/admin/storage-machines",
        "/api/v1/data-server/wanted-blobs",
    ];

    // Act
    let mut statuses = Vec::new();
    for path in paths {
        statuses.push(stack.as_token(MACHINE_TOKEN, "GET", path, b"").await.status);
    }

    // Assert
    assert_eq!(statuses, [401, 401, 401, 403]);
    assert!(stack.script.log().is_empty());
    assert!(stack.machine_auth.calls().is_empty());
    stack.stop().await;
}

#[tokio::test]
async fn a_removed_computer_only_gives_files_back_and_erases() {
    // Arrange
    let stack = Stack::start().await;

    // Act
    let mut reached = Vec::new();
    for (method, path, body) in operations() {
        let before = stack.script.log().len();
        let reply = stack.as_token(REMOVED_TOKEN, method, &path, body).await;
        if stack.script.log().len() > before {
            reached.push(path);
        } else {
            // The reading connection is let in too, but this is no WebSocket request.
            let expected = if path.ends_with("/reading-channel") {
                400
            } else {
                403
            };
            assert_eq!(reply.status, expected, "{path}");
        }
    }

    // Assert
    assert_eq!(
        reached,
        [
            "/api/v1/storage-machine/work-orders".to_owned(),
            "/api/v1/storage-machine/lost-copies".to_owned(),
            format!("/api/v1/storage-machine/repair-offers/{BLOB}/pieces/0?stored_len=3"),
            "/api/v1/storage-machine/full-erasures".to_owned(),
        ]
    );
    stack.stop().await;
}
