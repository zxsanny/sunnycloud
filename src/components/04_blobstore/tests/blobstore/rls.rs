//! AC-3: the API role sees only the scoped account's rows of `blobs` and `blob_gc`, no rows without a scope,
//! and cannot write another account's row. Rows are written as the schema owner; every read is made as
//! `sunnycloud`. The system-scope read is not probed here: see the report of AZ-3723.

use sc_db::{DbError, RunError, Scope};
use sqlx::Connection;
use uuid::Uuid;

use crate::blobstore::support::{API, Fixture, account, blob, gc_row};

const COUNTS: &str = "SELECT (SELECT count(*) FROM blobs), (SELECT count(*) FROM blob_gc)";
const FOREIGN_COUNTS: &str = "SELECT (SELECT count(*) FROM blobs WHERE account_id <> $1), \
                              (SELECT count(*) FROM blob_gc WHERE account_id <> $1)";

pub struct Accounts {
    pub fixture: Fixture,
    pub a: Uuid,
    pub b: Uuid,
    pub b_blobs: Vec<Uuid>,
}

/// Each account owns a committed blob and a `gc_pending` blob with its queue entry.
pub async fn two_accounts() -> Accounts {
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let mut b_blobs = Vec::new();
    for owner in [a, b] {
        account(&mut conn, owner).await;
        let (committed, pending) = (Uuid::new_v4(), Uuid::new_v4());
        blob(&mut conn, committed, owner, "committed", Some(10))
            .await
            .expect("committed blob");
        blob(&mut conn, pending, owner, "gc_pending", Some(10))
            .await
            .expect("pending blob");
        gc_row(&mut conn, pending, owner, "deleted")
            .await
            .expect("queue entry");
        if owner == b {
            b_blobs = vec![committed, pending];
        }
    }
    conn.close().await.expect("close owner connection");
    Accounts {
        fixture,
        a,
        b,
        b_blobs,
    }
}

/// AC-3: one world of two accounts; scoped to B the API role reads B's rows of both tables and no row of A, an
/// unscoped read sees nothing, and scoped to B it cannot write a row of A.
#[tokio::test]
async fn the_api_role_reads_only_the_scoped_accounts_rows_none_without_a_scope_and_cannot_write_another_accounts_row()
 {
    // Arrange
    let accounts = two_accounts().await;
    let mut unscoped_conn = accounts.fixture.db.conn_as(API).await;

    // Act
    let counts: (i64, i64) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_as(COUNTS).fetch_one(tx.conn()).await
        })
        .await
        .expect("scoped read");
    let mut ids: Vec<Uuid> = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_scalar("SELECT id FROM blobs")
                .fetch_all(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let foreign: (i64, i64) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_as(FOREIGN_COUNTS)
                .bind(accounts.b)
                .fetch_one(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let unscoped: (i64, i64) = sqlx::query_as(COUNTS)
        .fetch_one(&mut unscoped_conn)
        .await
        .expect("unscoped read");
    let write = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query(
                "INSERT INTO blobs (id, account_id, state, wrapped_key, master_key_id, created_at) \
                 VALUES ($1, $2, 'uploading', '\\x00', 1, 'epoch'::timestamptz)",
            )
            .bind(Uuid::new_v4())
            .bind(accounts.a)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)
        })
        .await;

    // Assert
    ids.sort();
    let mut expected = accounts.b_blobs.clone();
    expected.sort();
    assert_eq!(counts, (2, 1), "scoped to b reads b rows of both tables");
    assert_eq!(ids, expected, "scoped to b reads b rows of both tables");
    assert_eq!(foreign, (0, 0), "scoped to b reads no row of a");
    assert_eq!(unscoped, (0, 0), "read with no scope set sees no rows");
    assert!(
        matches!(&write, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
        "scoped to b cannot write a row of a: {write:?}"
    );
    unscoped_conn.close().await.expect("close api connection");
    accounts.fixture.finish().await;
}
