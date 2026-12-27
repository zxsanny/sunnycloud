//! AC-1: the rules of the `quota` table (data_model 8.2): a negative counter and a quota row of an unknown or a
//! deleted account are refused.

use crate::support;

use sqlx::Connection;
use support::{Harness, account, insert_quota};
use uuid::Uuid;

const CHECK_VIOLATION: &str = "23514";

fn sqlstate(error: &sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(|database| database.code())
        .map(|code| code.into_owned())
        .unwrap_or_else(|| format!("not a database error: {error}"))
}

#[tokio::test]
async fn used_or_reserved_below_zero_violates_the_check() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    account(&mut conn, a).await;
    account(&mut conn, b).await;

    // Act
    let negative_used = insert_quota(&mut conn, a, None, -1, 0).await;
    let negative_reserved = insert_quota(&mut conn, b, None, 0, -1).await;

    // Assert
    for result in [negative_used, negative_reserved] {
        let error = result.expect_err("a negative counter is refused");
        assert_eq!(sqlstate(&error), CHECK_VIOLATION);
    }
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}

#[tokio::test]
async fn quota_row_of_an_unknown_account_or_of_a_deleted_account_is_refused() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let owner = Uuid::new_v4();
    account(&mut conn, owner).await;
    insert_quota(&mut conn, owner, None, 0, 0)
        .await
        .expect("insert quota row");

    // Act
    let unknown = insert_quota(&mut conn, Uuid::new_v4(), None, 0, 0).await;
    let delete_owner = sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(owner)
        .execute(&mut conn)
        .await;

    // Assert
    for error in [
        unknown.expect_err("unknown account"),
        delete_owner.expect_err("account with a quota row"),
    ] {
        assert!(["23503", "23001"].contains(&sqlstate(&error).as_str()));
    }
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}
