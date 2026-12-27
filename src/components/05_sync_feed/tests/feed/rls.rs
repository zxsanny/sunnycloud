//! AC-2: the runtime role sees only the scoped account's feed row, no row without a scope and cannot change
//! another account's row. Rows are written as the schema owner; every read is made as `sunnycloud`.
//!
//! The system-scope half of AC-2 (system scope sees both rows) is in `system_scope_repo.rs`, the only file of
//! this crate on `scripts/ci/run-system-allowlist.txt`.

use sc_db::Scope;
use sqlx::Connection;
use uuid::Uuid;

use crate::feed::support::{API, Fixture, account_with_feed, root_node};

const READ: &str = "SELECT account_id FROM account_feeds ORDER BY account_id";

pub struct Accounts {
    pub fixture: Fixture,
    pub a: Uuid,
    pub b: Uuid,
}

pub async fn two_accounts() -> Accounts {
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    account_with_feed(&mut conn, a, 100).await;
    account_with_feed(&mut conn, b, 200).await;
    conn.close().await.expect("close owner connection");
    Accounts { fixture, a, b }
}

async fn visible_to(accounts: &Accounts, scope: Uuid) -> Vec<Uuid> {
    accounts
        .fixture
        .api
        .run(Scope::Account(scope), async |tx| {
            sqlx::query_scalar(READ).fetch_all(tx.conn()).await
        })
        .await
        .expect("scoped read")
}

/// `scoped_to_b_sees_only_the_row_of_b`, `scoped_to_a_sees_only_the_row_of_a`,
/// `scoped_to_b_cannot_change_the_row_of_a`, `read_with_no_scope_set_sees_no_row`,
/// `policy_admits_system_scope_next_to_the_account_match` and
/// `the_node_seq_of_a_is_invisible_and_unchangeable_under_the_scope_of_b` on one world: none of them changes a
/// row (every refused or hidden update touches 0 rows), so they do not see each other.
#[tokio::test]
async fn the_feed_row_policy_scopes_reads_hides_foreign_rows_and_admits_the_system_scope() {
    // Arrange
    let accounts = two_accounts().await;
    let mut api_conn = accounts.fixture.db.conn_as(API).await;
    let mut owner = accounts.fixture.owner_conn().await;
    let node = root_node(&mut owner, accounts.a).await;

    // Act
    let visible_to_b = visible_to(&accounts, accounts.b).await;
    let visible_to_a = visible_to(&accounts, accounts.a).await;
    let changed = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query("UPDATE account_feeds SET seq = seq + 1 WHERE account_id = $1")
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
        "SELECT qual FROM pg_policies WHERE schemaname = 'public' AND tablename = 'account_feeds'",
    )
    .fetch_one(&mut owner)
    .await
    .expect("read the feed policy");
    let (seen, node_changed) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            let seen: i64 = sqlx::query_scalar("SELECT count(*) FROM nodes")
                .fetch_one(tx.conn())
                .await?;
            let changed = sqlx::query("UPDATE nodes SET seq = seq + 1000")
                .execute(tx.conn())
                .await?
                .rows_affected();
            Ok::<_, sqlx::Error>((seen, changed))
        })
        .await
        .expect("scoped statements");
    let node_seq: i64 = sqlx::query_scalar("SELECT seq FROM nodes WHERE id = $1")
        .bind(node)
        .fetch_one(&mut owner)
        .await
        .expect("read the node");

    // Assert
    assert_eq!(visible_to_b, vec![accounts.b], "scoped to b sees only b");
    assert_eq!(visible_to_a, vec![accounts.a], "scoped to a sees only a");
    assert_eq!(changed, 0, "scoped to b cannot change the row of a");
    assert!(unscoped.is_empty(), "no scope set sees no row");
    assert!(
        policy.contains("'system'"),
        "the policy admits the system scope: {policy}"
    );
    assert_eq!(
        (seen, node_changed),
        (0, 0),
        "the node seq of a is invisible and unchangeable under b"
    );
    assert_eq!(node_seq, 0, "the node seq of a is unchanged");
    api_conn.close().await.expect("close api connection");
    owner.close().await.expect("close owner connection");
    accounts.fixture.finish().await;
}

/// The counter row of `account` as the schema owner reads it: `(epoch, seq)`.
async fn feed_row_of(accounts: &Accounts, account: Uuid) -> (i64, i64) {
    let mut conn = accounts.fixture.owner_conn().await;
    let row = sqlx::query_as("SELECT epoch, seq FROM account_feeds WHERE account_id = $1")
        .bind(account)
        .fetch_one(&mut conn)
        .await
        .expect("read the feed row");
    conn.close().await.expect("close owner connection");
    row
}

#[tokio::test]
async fn an_unfiltered_update_under_the_scope_of_b_leaves_the_feed_row_of_a_identical() {
    // Arrange
    let accounts = two_accounts().await;
    let before = feed_row_of(&accounts, accounts.a).await;

    // Act
    let changed = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query("UPDATE account_feeds SET seq = seq + 1000, epoch = epoch + 1")
                .execute(tx.conn())
                .await
                .map(|done| done.rows_affected())
        })
        .await
        .expect("scoped update");

    // Assert
    assert_eq!(changed, 1);
    assert_eq!(feed_row_of(&accounts, accounts.a).await, before);
    assert_eq!(feed_row_of(&accounts, accounts.b).await, (201, 1000));
    accounts.fixture.finish().await;
}
