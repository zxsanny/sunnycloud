//! AC-1: the key and check rules of `share_links` (data_model 8.1): a unique token hash, a 32-byte token hash and
//! the composite foreign key to a node of the same account.

use sqlx::Connection;
use uuid::Uuid;

use crate::sharing::harness::{Harness, account_with_file, link, sqlstate};

const UNIQUE_VIOLATION: &str = "23505";
const CHECK_VIOLATION: &str = "23514";
const FOREIGN_KEY_VIOLATION: &str = "23503";

#[tokio::test]
async fn a_second_link_with_the_same_token_hash_is_refused() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let owner = Uuid::new_v4();
    let file = account_with_file(&mut conn, owner).await;
    link(&mut conn, owner, file, 1).await.expect("first link");

    // Act
    let duplicate = link(&mut conn, owner, file, 1).await;
    let other = link(&mut conn, owner, file, 2).await;

    // Assert
    let error = duplicate.expect_err("duplicate token hash");
    assert_eq!(sqlstate(&error), UNIQUE_VIOLATION);
    assert!(other.is_ok());
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}

#[tokio::test]
async fn a_token_hash_that_is_not_32_bytes_is_refused() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let owner = Uuid::new_v4();
    let file = account_with_file(&mut conn, owner).await;

    // Act
    let short = sqlx::query(
        "INSERT INTO share_links (id, account_id, node_id, token_hash, expires_at, created_at) \
         VALUES ($1, $2, $3, '\\x00', 'epoch'::timestamptz, 'epoch'::timestamptz)",
    )
    .bind(Uuid::new_v4())
    .bind(owner)
    .bind(file)
    .execute(&mut conn)
    .await;

    // Assert
    assert_eq!(sqlstate(&short.expect_err("short hash")), CHECK_VIOLATION);
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}

#[tokio::test]
async fn a_link_cannot_name_the_node_of_another_account() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let file_of_a = account_with_file(&mut conn, a).await;
    account_with_file(&mut conn, b).await;

    // Act
    let crossed = link(&mut conn, b, file_of_a, 1).await;

    // Assert
    let error = crossed.expect_err("composite foreign key");
    assert_eq!(sqlstate(&error), FOREIGN_KEY_VIOLATION);
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}
