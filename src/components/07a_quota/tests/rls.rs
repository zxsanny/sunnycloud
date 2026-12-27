//! AC-2: the runtime role sees only the scoped account's quota row, and no row without a scope. Rows are
//! written as the schema owner; every read is made as `sunnycloud`.
//!
//! The system-scope half of AC-2 (system scope sees both rows) is in `rls/system_scope_repo.rs`, the only file of
//! this crate on `scripts/ci/run-system-allowlist.txt`.

use crate::support;
#[path = "rls/system_scope_repo.rs"]
mod system_scope_repo;

use sc_db::Scope;
use sqlx::Connection;
use support::{Harness, account_with_quota};
use uuid::Uuid;

const READ: &str = "SELECT account_id FROM quota ORDER BY account_id";

struct Accounts {
    harness: Harness,
    a: Uuid,
    b: Uuid,
}

async fn two_accounts() -> Accounts {
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    account_with_quota(&mut conn, a, Some(1000), 10, 1).await;
    account_with_quota(&mut conn, b, None, 20, 2).await;
    conn.close().await.expect("close fixture connection");
    Accounts { harness, a, b }
}

async fn visible_to(accounts: &Accounts, scope: Uuid) -> Vec<Uuid> {
    accounts
        .harness
        .api
        .run(Scope::Account(scope), async |tx| {
            sqlx::query_scalar(READ).fetch_all(tx.conn()).await
        })
        .await
        .expect("scoped read")
}

/// `scoped_to_b_sees_only_the_row_of_b`, `scoped_to_a_sees_only_the_row_of_a`,
/// `scoped_to_b_cannot_change_the_row_of_a`, `read_with_no_scope_set_sees_no_row` and
/// `policy_admits_system_scope_next_to_the_account_match` on one world: the hidden update touches 0 rows, so no
/// case changes what another reads.
#[tokio::test]
async fn the_quota_policy_scopes_reads_hides_foreign_rows_and_admits_the_system_scope() {
    // Arrange
    let accounts = two_accounts().await;
    let mut api_conn = accounts.harness.db.conn_as(support::API).await;
    let mut fixture_conn = accounts.harness.fixture_conn().await;

    // Act
    let visible_to_b = visible_to(&accounts, accounts.b).await;
    let visible_to_a = visible_to(&accounts, accounts.a).await;
    let changed = accounts
        .harness
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query("UPDATE quota SET used_bytes = 0 WHERE account_id = $1")
                .bind(accounts.a)
                .execute(tx.conn())
                .await
                .map(|done| done.rows_affected())
        })
        .await
        .expect("scoped update");
    let unscoped: Vec<Uuid> = sqlx::query_scalar(READ)
        .fetch_all(&mut api_conn)
        .await
        .expect("unscoped read");
    let policy: String = sqlx::query_scalar(
        "SELECT qual FROM pg_policies WHERE schemaname = 'public' AND tablename = 'quota'",
    )
    .fetch_one(&mut fixture_conn)
    .await
    .expect("read the quota policy");

    // Assert
    assert_eq!(visible_to_b, vec![accounts.b], "scoped to b sees only b");
    assert_eq!(visible_to_a, vec![accounts.a], "scoped to a sees only a");
    assert_eq!(changed, 0, "scoped to b cannot change the row of a");
    assert!(unscoped.is_empty(), "no scope set sees no row");
    assert!(
        policy.contains("'system'"),
        "the policy admits the system scope: {policy}"
    );
    api_conn.close().await.expect("close api connection");
    fixture_conn
        .close()
        .await
        .expect("close fixture connection");
    accounts.harness.finish().await;
}
