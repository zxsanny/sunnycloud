//! AC-3 (ST-06-8, NFT-SEC-46): the runtime role sees only the scoped account's links and no link without a scope. Rows are written as the schema owner; every read is made as `sunnycloud`. The single
//! system-scope lookup by token hash belongs to the lookup task, whose repository module is the file that needs
//! the `run_system` allowlist line.

use sc_db::{DbError, RunError, Scope};
use sqlx::Connection;
use uuid::Uuid;

use crate::sharing::harness::{API, Harness, account_with_file, link};

const REVOKED_AT_MICROS: i64 = 1_800_000_000_000_000;
const READ: &str = "SELECT account_id FROM share_links ORDER BY token_hash";

struct Accounts {
    harness: Harness,
    a: Uuid,
    b: Uuid,
    file_of_a: Uuid,
}

async fn two_accounts() -> Accounts {
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let file_of_a = account_with_file(&mut conn, a).await;
    let file_of_b = account_with_file(&mut conn, b).await;
    link(&mut conn, a, file_of_a, 1).await.expect("link of a");
    link(&mut conn, b, file_of_b, 2).await.expect("link of b");
    conn.close().await.expect("close fixture connection");
    Accounts {
        harness,
        a,
        b,
        file_of_a,
    }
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

/// `scoped_to_b_sees_only_the_link_of_b`, `scoped_to_a_sees_only_the_link_of_a`,
/// `read_with_no_scope_set_sees_no_link`, `scoped_to_b_cannot_change_or_delete_the_link_of_a`,
/// `scoped_to_b_cannot_insert_a_link_for_a` and `policy_admits_system_scope_next_to_the_account_match` on one
/// world: the refused insert rolls back and the hidden update and delete touch 0 rows, so no case changes what
/// another reads.
#[tokio::test]
async fn the_share_link_policy_scopes_reads_hides_foreign_links_and_admits_the_system_scope() {
    // Arrange
    let accounts = two_accounts().await;
    let mut api_conn = accounts.harness.db.conn_as(API).await;
    let mut fixture_conn = accounts.harness.fixture_conn().await;

    // Act
    let visible_to_b = visible_to(&accounts, accounts.b).await;
    let visible_to_a = visible_to(&accounts, accounts.a).await;
    let unscoped: Vec<Uuid> = sqlx::query_scalar(READ)
        .fetch_all(&mut api_conn)
        .await
        .expect("unscoped read");
    let (updated, deleted) = accounts
        .harness
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            let updated = sqlx::query(
                "UPDATE share_links \
                 SET revoked_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
                 WHERE account_id = $1",
            )
            .bind(accounts.a)
            .bind(REVOKED_AT_MICROS)
            .execute(tx.conn())
            .await?
            .rows_affected();
            let deleted = sqlx::query("DELETE FROM share_links WHERE account_id = $1")
                .bind(accounts.a)
                .execute(tx.conn())
                .await?
                .rows_affected();
            Ok::<_, sqlx::Error>((updated, deleted))
        })
        .await
        .expect("scoped write");
    let visible_to_a_after = visible_to(&accounts, accounts.a).await;
    let insert = accounts
        .harness
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            link(tx.conn(), accounts.a, accounts.file_of_a, 9)
                .await
                .map_err(DbError::from)
        })
        .await;
    let policy: String = sqlx::query_scalar(
        "SELECT qual FROM pg_policies WHERE schemaname = 'public' AND tablename = 'share_links'",
    )
    .fetch_one(&mut fixture_conn)
    .await
    .expect("read the share_links policy");

    // Assert
    assert_eq!(visible_to_b, vec![accounts.b], "scoped to b sees only b");
    assert_eq!(visible_to_a, vec![accounts.a], "scoped to a sees only a");
    assert!(unscoped.is_empty(), "no scope set sees no link");
    assert_eq!(
        (updated, deleted),
        (0, 0),
        "scoped to b cannot change or delete the link of a"
    );
    assert_eq!(
        visible_to_a_after,
        vec![accounts.a],
        "the link of a is still there"
    );
    assert!(
        matches!(&insert, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
        "scoped to b cannot insert a link for a: {insert:?}"
    );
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
