//! The API role sees only the scoped account's rows of `upload_sessions` and `commit_receipts`, no rows
//! without a scope, and cannot write another account's row. Rows are written as the schema owner; every read
//! is made as `sunnycloud`. The system-scope read is not probed here: see the report of AZ-3733.

use sc_db::{DbError, RunError, Scope};
use sqlx::Connection;
use uuid::Uuid;

use crate::transfer::support::{
    API, Fixture, Session, account, blob, insert_session, receipt, session,
};

const COUNTS: &str =
    "SELECT (SELECT count(*) FROM upload_sessions), (SELECT count(*) FROM commit_receipts)";
const FOREIGN_COUNTS: &str = "SELECT (SELECT count(*) FROM upload_sessions WHERE account_id <> $1), \
                              (SELECT count(*) FROM commit_receipts WHERE account_id <> $1)";

struct Accounts {
    fixture: Fixture,
    a: Uuid,
    b: Uuid,
    b_session: Uuid,
}

/// Each account owns two sessions and one receipt.
async fn two_accounts() -> Accounts {
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let mut b_session = Uuid::nil();
    for owner in [a, b] {
        account(&mut conn, owner).await;
        let first = session(&mut conn, owner, "one", 3 * 1024 * 1024).await;
        session(&mut conn, owner, "two", 0).await;
        receipt(&mut conn, owner, Uuid::new_v4(), 32)
            .await
            .expect("receipt");
        if owner == b {
            b_session = first;
        }
    }
    conn.close().await.expect("close owner connection");
    Accounts {
        fixture,
        a,
        b,
        b_session,
    }
}

/// One world of two accounts: scoped to B the API role reads B's rows of both tables, scoped to A it reads no row of
/// B, an unscoped read sees nothing, and scoped to B it cannot write a row of A.
#[tokio::test]
async fn the_api_role_reads_only_the_scoped_accounts_rows_none_without_a_scope_and_cannot_write_another_accounts_row()
 {
    // Arrange
    let accounts = two_accounts().await;
    let mut unscoped_conn = accounts.fixture.db.conn_as(API).await;
    let mut conn = accounts.fixture.owner_conn().await;
    let blob_id = Uuid::new_v4();
    blob(&mut conn, blob_id, accounts.a).await;
    conn.close().await.expect("close owner connection");
    let row = Session::new(accounts.a, blob_id, "intruder", 1);

    // Act
    let counts: (i64, i64) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_as(COUNTS).fetch_one(tx.conn()).await
        })
        .await
        .expect("scoped read");
    let by_id: Option<Uuid> = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_scalar("SELECT id FROM upload_sessions WHERE id = $1")
                .bind(accounts.b_session)
                .fetch_optional(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let foreign: (i64, i64) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            sqlx::query_as(FOREIGN_COUNTS)
                .bind(accounts.a)
                .fetch_one(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let b_session: Option<Uuid> = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            sqlx::query_scalar("SELECT id FROM upload_sessions WHERE id = $1")
                .bind(accounts.b_session)
                .fetch_optional(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let unscoped: (i64, i64) = sqlx::query_as(COUNTS)
        .fetch_one(&mut unscoped_conn)
        .await
        .expect("unscoped read");
    let session_result = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            insert_session(tx.conn(), &row).await.map_err(DbError::from)
        })
        .await;
    let receipt_result = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            receipt(tx.conn(), accounts.a, Uuid::new_v4(), 32)
                .await
                .map_err(DbError::from)
        })
        .await;

    // Assert
    assert_eq!(counts, (2, 1), "scoped to b reads b rows of both tables");
    assert_eq!(
        by_id,
        Some(accounts.b_session),
        "scoped to b reads b rows of both tables"
    );
    assert_eq!(foreign, (0, 0), "scoped to a reads no row of b");
    assert_eq!(b_session, None, "scoped to a reads no row of b");
    assert_eq!(unscoped, (0, 0), "read with no scope set sees no rows");
    for result in [session_result, receipt_result] {
        assert!(
            matches!(&result, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
            "scoped to b cannot write a row of a: {result:?}"
        );
    }
    unscoped_conn.close().await.expect("close api connection");
    accounts.fixture.finish().await;
}
