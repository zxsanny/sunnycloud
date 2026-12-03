//! AC-2 (AC-59): the runtime role sees only the scoped account's vault, no vault without a scope, cannot change
//! another account's vault and cannot insert a row for another account. Rows are written as
//! the schema owner; every read is made as `sunnycloud`.

use sc_db::{DbError, RunError, Scope};
use sqlx::Connection;
use uuid::Uuid;

use crate::harness::{API, Harness, account_with_folder, vault};

const READ: &str = "SELECT account_id FROM vaults ORDER BY account_id";

struct Accounts {
    harness: Harness,
    a: Uuid,
    b: Uuid,
    folder_of_b: Uuid,
}

async fn two_accounts() -> Accounts {
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let folder_of_a = account_with_folder(&mut conn, a).await;
    let folder_of_b = account_with_folder(&mut conn, b).await;
    vault(&mut conn, a, folder_of_a).await.expect("vault of a");
    vault(&mut conn, b, folder_of_b).await.expect("vault of b");
    conn.close().await.expect("close fixture connection");
    Accounts {
        harness,
        a,
        b,
        folder_of_b,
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

#[tokio::test]
async fn a_scope_sees_only_its_own_vault_and_no_scope_sees_none() {
    // Arrange
    let accounts = two_accounts().await;
    let mut conn = accounts.harness.db.conn_as(API).await;

    // Act
    let visible_to_a = visible_to(&accounts, accounts.a).await;
    let visible_to_b = visible_to(&accounts, accounts.b).await;
    let visible_without_scope: Vec<Uuid> = sqlx::query_scalar(READ)
        .fetch_all(&mut conn)
        .await
        .expect("unscoped read");

    // Assert
    assert_eq!(
        visible_to_a,
        vec![accounts.a],
        "scoped to a sees only the vault of a"
    );
    assert_eq!(
        visible_to_b,
        vec![accounts.b],
        "scoped to b sees only the vault of b"
    );
    assert!(
        visible_without_scope.is_empty(),
        "read with no scope set sees no vault"
    );
    conn.close().await.expect("close api connection");
    accounts.harness.finish().await;
}

#[tokio::test]
async fn scoped_to_b_cannot_change_or_delete_the_vault_of_a_nor_insert_one_for_a_third_party() {
    // Arrange
    let accounts = two_accounts().await;

    // Act
    let (updated, deleted) = accounts
        .harness
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            let updated =
                sqlx::query("UPDATE vaults SET header = '\\x00'::bytea WHERE account_id = $1")
                    .bind(accounts.a)
                    .execute(tx.conn())
                    .await?
                    .rows_affected();
            let deleted = sqlx::query("DELETE FROM vaults WHERE account_id = $1")
                .bind(accounts.a)
                .execute(tx.conn())
                .await?
                .rows_affected();
            Ok::<_, sqlx::Error>((updated, deleted))
        })
        .await
        .expect("scoped write");
    let insert_for_b = accounts
        .harness
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            vault(tx.conn(), accounts.b, accounts.folder_of_b)
                .await
                .map_err(DbError::from)
        })
        .await;

    // Assert
    assert_eq!(
        (updated, deleted),
        (0, 0),
        "scoped to b cannot change or delete the vault of a"
    );
    assert_eq!(
        visible_to(&accounts, accounts.a).await,
        vec![accounts.a],
        "the vault of a is untouched"
    );
    assert!(
        matches!(&insert_for_b, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
        "scoped to a cannot insert a vault for b: {insert_for_b:?}"
    );
    accounts.harness.finish().await;
}

#[tokio::test]
async fn policy_admits_system_scope_next_to_the_account_match() {
    // Arrange
    let accounts = two_accounts().await;
    let mut conn = accounts.harness.fixture_conn().await;

    // Act
    let policy: String = sqlx::query_scalar(
        "SELECT qual FROM pg_policies WHERE schemaname = 'public' AND tablename = 'vaults'",
    )
    .fetch_one(&mut conn)
    .await
    .expect("read the vaults policy");

    // Assert
    assert!(policy.contains("'system'"), "{policy}");
    conn.close().await.expect("close fixture connection");
    accounts.harness.finish().await;
}
