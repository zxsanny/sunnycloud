//! AC-4: a missing feed row becomes `AccountFeedMissing` and a database failure the unexpected tier, and no
//! message holds SQL or constraint text.

use std::error::Error;

use contracts::{ChangeFeedError, FeedHorizonError, FeedStampError};
use sc_db::{DbError, RunError, Scope};
use sunnycloud_sync_feed::{account_feed_missing, horizon_error, read_error, stamp_error};
use uuid::Uuid;

use crate::feed::support::Fixture;

const FORBIDDEN_TEXT: [&str; 7] = [
    "account_feeds",
    "SQLSTATE",
    "violates",
    "constraint",
    "INSERT",
    "SELECT",
    "foreign key",
];

fn assert_no_database_text(message: &str) {
    for word in FORBIDDEN_TEXT {
        assert!(!message.contains(word), "{word} in {message:?}");
    }
}

fn closure_or_db(error: RunError<DbError>) -> DbError {
    match error {
        RunError::Closure(error) | RunError::Db(error) => error,
    }
}

/// `account_without_a_feed_row_is_account_feed_missing`,
/// `constraint_violation_is_the_unexpected_tier_without_constraint_text` and
/// `lost_connection_is_the_unexpected_tier_in_all_three_ports` on one fixture. The lost connection comes last:
/// it terminates a backend of the pool.
#[tokio::test]
async fn failures_become_their_error_tier_without_database_text() {
    // Arrange
    let fixture = Fixture::new().await;
    let account = Uuid::new_v4();
    let unknown_account = Uuid::new_v4();
    let lost_account = Uuid::new_v4();

    // Act
    let row: Option<i64> = fixture
        .api
        .run(Scope::Account(account), async |tx| {
            sqlx::query_scalar("SELECT seq FROM account_feeds WHERE account_id = $1")
                .bind(account)
                .fetch_optional(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let missing = account_feed_missing(account);
    let violation = fixture
        .api
        .run(Scope::Account(unknown_account), async |tx| {
            sqlx::query("INSERT INTO account_feeds (account_id, epoch) VALUES ($1, 1)")
                .bind(unknown_account)
                .execute(tx.conn())
                .await?;
            Ok::<_, DbError>(())
        })
        .await;
    let lost = fixture
        .api
        .run(Scope::Account(lost_account), async |tx| {
            let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
                .fetch_one(tx.conn())
                .await?;
            fixture
                .db
                .admin_exec(&format!("SELECT pg_terminate_backend({pid})"))
                .await;
            sqlx::query("UPDATE account_feeds SET seq = seq + 1 WHERE account_id = $1")
                .bind(lost_account)
                .execute(tx.conn())
                .await?;
            Ok::<_, DbError>(())
        })
        .await;

    // Assert
    assert_eq!(row, None, "a missing feed row");
    assert!(
        matches!(missing, FeedStampError::AccountFeedMissing),
        "a missing feed row"
    );
    assert_no_database_text(&missing.to_string());
    assert_eq!(missing.to_string(), "account feed missing");

    let violation_cause = closure_or_db(violation.expect_err("the account does not exist"));
    assert_eq!(
        violation_cause,
        DbError::ForeignKeyViolation,
        "a constraint violation"
    );
    let violation_error = stamp_error(violation_cause);
    assert_eq!(
        violation_error.to_string(),
        "unexpected failure",
        "a constraint violation"
    );
    assert_no_database_text(&violation_error.to_string());
    assert!(
        violation_error.source().is_some(),
        "a constraint violation keeps its source"
    );

    let cause = closure_or_db(lost.expect_err("the connection is gone"));
    let stamp = stamp_error(cause.clone());
    let horizon = horizon_error(cause.clone());
    let read = read_error(cause.clone());
    let FeedStampError::Unexpected(source) = &stamp else {
        panic!("a lost connection: expected the unexpected tier, got {stamp:?}");
    };
    assert_eq!(
        source.to_string(),
        cause.to_string(),
        "a lost connection keeps its source"
    );
    assert!(
        matches!(horizon, FeedHorizonError::Unexpected(_)),
        "a lost connection: horizon"
    );
    assert!(
        matches!(read, ChangeFeedError::Unexpected(_)),
        "a lost connection: read"
    );
    for message in [stamp.to_string(), horizon.to_string(), read.to_string()] {
        assert_eq!(message, "unexpected failure", "a lost connection");
        assert_no_database_text(&message);
    }
    fixture.finish().await;
}
