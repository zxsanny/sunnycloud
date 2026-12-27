//! AC-1 (row-level security): the API role sees only the scoped account's rows of `nodes` and `revisions`, no
//! rows without a scope, and cannot write another account's row. Rows are written as the schema owner; every
//! read is made as `sunnycloud`. The system-scope read is not probed here: see the report of AZ-3706.

use sc_db::{DbError, RunError, Scope};
use sqlx::Connection;
use uuid::Uuid;

use crate::tree::support::{
    API, Fixture, RevisionRow, account_with_root, blob, file_with_revision, node_row, revision,
};

const COUNTS: &str = "SELECT (SELECT count(*) FROM nodes), (SELECT count(*) FROM revisions)";
const FOREIGN_COUNTS: &str = "SELECT (SELECT count(*) FROM nodes WHERE account_id <> $1), \
                              (SELECT count(*) FROM revisions WHERE account_id <> $1)";

struct Accounts {
    fixture: Fixture,
    a: Uuid,
    b: Uuid,
    b_root: Uuid,
}

/// Each account owns a root and a file with a current revision: two nodes and one revision.
async fn two_accounts() -> Accounts {
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let mut b_root = Uuid::nil();
    for owner in [a, b] {
        let root = account_with_root(&mut conn, owner).await;
        file_with_revision(&mut conn, owner, root, "f.txt").await;
        if owner == b {
            b_root = root;
        }
    }
    conn.close().await.expect("close owner connection");
    Accounts {
        fixture,
        a,
        b,
        b_root,
    }
}

fn assert_policy_refusal<T: std::fmt::Debug>(outcome: Result<T, RunError<DbError>>, case: &str) {
    assert!(
        matches!(&outcome, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
        "{case}: {outcome:?}"
    );
}

/// `scoped_to_b_reads_the_rows_of_b_only`, `read_with_no_scope_set_sees_no_rows`,
/// `scoped_to_a_cannot_write_a_node_of_b`, `scoped_to_a_cannot_write_a_revision_of_b` and
/// `scoped_to_a_cannot_change_or_delete_the_rows_of_b` on one world. The reads come first: the refused writes
/// roll back and the revision case adds a blob and a file of b through the schema owner only after them.
#[tokio::test]
async fn row_level_security_scopes_reads_refuses_foreign_writes_and_hides_foreign_rows_from_changes()
 {
    // Arrange
    let accounts = two_accounts().await;
    let mut unscoped_conn = accounts.fixture.db.conn_as(API).await;

    // Act
    let own: (i64, i64) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            sqlx::query_as(COUNTS).fetch_one(tx.conn()).await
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
    let node_write = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            node_row(
                tx.conn(),
                Uuid::new_v4(),
                accounts.b,
                Some(accounts.b_root),
                "folder",
                "x",
                "x",
            )
            .await
            .map_err(DbError::from)
        })
        .await;
    let (blob_id, file) = (Uuid::new_v4(), Uuid::new_v4());
    let mut conn = accounts.fixture.owner_conn().await;
    blob(&mut conn, blob_id, accounts.b).await;
    node_row(
        &mut conn,
        file,
        accounts.b,
        Some(accounts.b_root),
        "file",
        "g",
        "g",
    )
    .await
    .expect("file of b");
    conn.close().await.expect("close owner connection");
    let revision_write = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            revision(tx.conn(), &RevisionRow::new(accounts.b, file, blob_id))
                .await
                .map_err(DbError::from)
        })
        .await;
    let (updated, deleted) = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            let updated = sqlx::query(
                "UPDATE nodes SET updated_at = 'epoch'::timestamptz WHERE account_id = $1",
            )
            .bind(accounts.b)
            .execute(tx.conn())
            .await?
            .rows_affected();
            let deleted = sqlx::query("DELETE FROM revisions WHERE account_id = $1")
                .bind(accounts.b)
                .execute(tx.conn())
                .await?
                .rows_affected();
            Ok::<_, DbError>((updated, deleted))
        })
        .await
        .expect("statements on rows that are not visible");

    // Assert
    assert_eq!(own, (2, 1), "scoped to b reads the rows of b");
    assert_eq!(
        foreign,
        (0, 0),
        "scoped to b reads no row of another account"
    );
    assert_eq!(unscoped, (0, 0), "no scope set sees no rows");
    assert_policy_refusal(node_write, "scoped to a cannot write a node of b");
    assert_policy_refusal(revision_write, "scoped to a cannot write a revision of b");
    assert_eq!(
        (updated, deleted),
        (0, 0),
        "scoped to a cannot change or delete the rows of b"
    );
    unscoped_conn.close().await.expect("close api connection");
    accounts.fixture.finish().await;
}
