//! AZ-4712 (ADR-021) at the HTTP boundary: a member of a share of the owner's vault root reads the owner's header with
//! its quoted `ETag` and reports a failed unlock; an ended share answers 404 before 20 is asked; the member has no
//! route that replaces the header.

use contracts::{
    ETag, ShareRole, SharedScope, SharedVaultHeader, UserShareError, VaultError, VaultHeader,
};
use serde_json::json;
use uuid::Uuid;

use super::support::{H0_TAG, ROOT, Stack, VAULT, quoted};
use crate::auth::support::MEMBER_ACCOUNT;

const OPEN: &str = "UserShareService::open";
const GET_SHARED: &str = "VaultService::get_shared_header";
const REPORT_SHARED: &str = "VaultService::report_shared_unlock_failure";
const SHARE: Uuid = Uuid::from_u128(0x5A);
const OWNER: Uuid = Uuid::from_u128(0x0E);

fn path(tail: &str) -> String {
    format!("/api/v1/received-shares/{SHARE}/vault{tail}")
}

fn scope() -> SharedScope {
    SharedScope::from_share(SHARE, OWNER, MEMBER_ACCOUNT, ROOT, ShareRole::Viewer)
}

#[tokio::test]
async fn a_member_reads_the_owners_header_with_its_etag() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(OPEN, Ok::<_, UserShareError>(scope()));
    stack.script.push(
        GET_SHARED,
        Ok::<_, VaultError>(SharedVaultHeader {
            vault_id: VAULT,
            header: VaultHeader {
                header: b"H0".to_vec(),
                etag: ETag(H0_TAG.to_owned()),
                root_node_id: ROOT,
            },
        }),
    );

    // Act
    let answer = stack.as_member("GET", &path(""), &[], "").await;

    // Assert
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("etag"), Some(quoted(H0_TAG).as_str()));
    assert_eq!(
        answer.json(),
        json!({"id": VAULT, "header": "SDA=", "root_node_id": ROOT})
    );
    assert_eq!(
        stack.vault_calls(),
        [format!("{GET_SHARED} ({:?},)", scope())]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_members_unlock_failure_is_reported_with_the_opened_share() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(OPEN, Ok::<_, UserShareError>(scope()));
    stack.script.push(REPORT_SHARED, Ok::<_, VaultError>(()));

    // Act
    let answer = stack
        .as_member("POST", &path("/unlock-failures"), &[], "{}")
        .await;

    // Assert
    assert_eq!(answer.status, 204);
    assert_eq!(
        stack.vault_calls(),
        [format!("{REPORT_SHARED} ({:?},)", scope())]
    );
    stack.stop().await;
}

#[tokio::test]
async fn an_ended_share_is_404_before_the_vault_is_asked_and_no_route_replaces_the_header() {
    // Arrange
    let stack = Stack::start().await;
    for _ in 0..2 {
        stack
            .script
            .push(OPEN, Err::<SharedScope, _>(UserShareError::NotFound));
    }

    // Act
    let read = stack.as_member("GET", &path(""), &[], "").await;
    let report = stack
        .as_member("POST", &path("/unlock-failures"), &[], "")
        .await;
    let replace = stack
        .as_member("PUT", &path("/header"), &[], r#"{"header":"SDE="}"#)
        .await;

    // Assert
    assert_eq!(
        (read.status, report.status, replace.status),
        (404, 404, 404)
    );
    assert!(stack.vault_calls().is_empty());
    stack.stop().await;
}
