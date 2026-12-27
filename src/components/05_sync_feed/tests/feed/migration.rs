//! AC-1: the foreign-key and key rules of `account_feeds` (data_model 7.1): a feed row of an unknown account, of a
//! deleted account or a second row for one account is refused.

use sqlx::Connection;
use uuid::Uuid;

use crate::feed::support::{Fixture, account_with_feed, feed_row, sqlstate};

const FOREIGN_KEY_REFUSALS: [&str; 2] = ["23503", "23001"];

#[tokio::test]
async fn feed_row_of_an_unknown_account_or_of_a_deleted_account_is_refused() {
    // Arrange
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let owner = Uuid::new_v4();
    account_with_feed(&mut conn, owner, 1).await;

    // Act
    let unknown = feed_row(&mut conn, Uuid::new_v4(), 1).await;
    let duplicate = feed_row(&mut conn, owner, 1).await;
    let delete_owner = sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(owner)
        .execute(&mut conn)
        .await;

    // Assert
    for error in [
        unknown.expect_err("unknown account"),
        delete_owner.expect_err("account with a feed row"),
    ] {
        assert!(FOREIGN_KEY_REFUSALS.contains(&sqlstate(&error).as_str()));
    }
    assert_eq!(
        sqlstate(&duplicate.expect_err("one row per account")),
        "23505"
    );
    conn.close().await.expect("close owner connection");
    fixture.finish().await;
}
