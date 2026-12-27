//! AC-3 and ST-01-2 (AC-59, NFT-SEC-46; AZ-3692 AC-2): the runtime role `sunnycloud` sees only the scoped
//! account's rows in the four account-scoped tables, and no rows without a scope. Rows are written as the schema
//! owner; every read is made as `sunnycloud`.

use crate::support;

use sc_db::Scope;
use sqlx::Connection;
use support::fixtures;
use support::{Harness, START};
use uuid::Uuid;

const COUNTS: &str = "SELECT \
    (SELECT count(*) FROM identities), (SELECT count(*) FROM sessions), \
    (SELECT count(*) FROM device_tokens), (SELECT count(*) FROM device_grants)";
const FOREIGN_COUNTS: &str = "SELECT \
    (SELECT count(*) FROM identities WHERE account_id <> $1), (SELECT count(*) FROM sessions WHERE account_id <> $1), \
    (SELECT count(*) FROM device_tokens WHERE account_id <> $1), (SELECT count(*) FROM device_grants WHERE account_id <> $1)";

struct Accounts {
    harness: Harness,
    b: Uuid,
}

async fn two_accounts() -> Accounts {
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let at = START.as_unix_micros();
    for (account, label) in [(a, "a"), (b, "b")] {
        fixtures::account(&mut conn, account, at).await;
        fixtures::scoped_rows(&mut conn, account, label, at).await;
    }
    conn.close().await.expect("close fixture connection");
    Accounts { harness, b }
}

/// Three reads on one two-account world: scoped to B reads one row per table (`scoped_to_b_reads_one_row_per_table`),
/// scoped to B reads no row of A (`scoped_to_b_reads_no_row_of_a`), and a read with no scope set sees no rows
/// (`read_with_no_scope_set_sees_no_rows`).
#[tokio::test]
async fn scoped_reads_see_only_the_scoped_account_and_an_unscoped_read_sees_nothing() {
    // Arrange
    let accounts = two_accounts().await;
    let mut unscoped_conn = accounts.harness.db.conn_as(support::API).await;

    // Act
    let own: (i64, i64, i64, i64) = accounts
        .harness
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_as(COUNTS).fetch_one(tx.conn()).await
        })
        .await
        .expect("scoped read");
    let foreign: (i64, i64, i64, i64) = accounts
        .harness
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_as(FOREIGN_COUNTS)
                .bind(accounts.b)
                .fetch_one(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let unscoped: (i64, i64, i64, i64) = sqlx::query_as(COUNTS)
        .fetch_one(&mut unscoped_conn)
        .await
        .expect("unscoped read");

    // Assert
    assert_eq!(own, (1, 1, 1, 1), "scoped_to_b_reads_one_row_per_table");
    assert_eq!(foreign, (0, 0, 0, 0), "scoped_to_b_reads_no_row_of_a");
    assert_eq!(
        unscoped,
        (0, 0, 0, 0),
        "read_with_no_scope_set_sees_no_rows"
    );
    unscoped_conn.close().await.expect("close api connection");
    accounts.harness.finish().await;
}
