//! AC-2: both tables refuse what the constraints of data_model 6.1 and 6.2 forbid; the API role has DML and no DDL.

use sc_db::{DbError, RunError, Scope};
use uuid::Uuid;

use crate::blobstore::support::{Fixture, account, blob, gc_row, refusal};

#[tokio::test]
async fn the_constraints_refuse_what_the_data_model_forbids() {
    // Arrange
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let (account_a, account_b) = (Uuid::new_v4(), Uuid::new_v4());
    let blob_a = Uuid::new_v4();
    account(&mut conn, account_a).await;
    account(&mut conn, account_b).await;
    blob(&mut conn, blob_a, account_a, "committed", Some(10))
        .await
        .expect("fixture blob");
    gc_row(&mut conn, blob_a, account_a, "deleted")
        .await
        .expect("fixture queue entry");
    let queueable = Uuid::new_v4();
    blob(&mut conn, queueable, account_a, "gc_pending", None)
        .await
        .expect("a blob that is not committed needs no size");

    // Act
    let refused = [
        refusal(blob(&mut conn, Uuid::new_v4(), account_a, "bogus", None).await),
        refusal(blob(&mut conn, Uuid::new_v4(), account_a, "committed", None).await),
        refusal(blob(&mut conn, Uuid::new_v4(), account_a, "uploading", Some(-1)).await),
        refusal(blob(&mut conn, blob_a, account_b, "uploading", None).await),
        refusal(blob(&mut conn, Uuid::new_v4(), Uuid::new_v4(), "uploading", None).await),
        refusal(gc_row(&mut conn, blob_a, account_a, "deleted").await),
        refusal(gc_row(&mut conn, queueable, account_b, "deleted").await),
        refusal(gc_row(&mut conn, queueable, account_a, "forgotten").await),
    ];

    // Assert
    let expected = [
        ("23514", "blobs_state_check"),
        ("23514", "blobs_committed_size_check"),
        ("23514", "blobs_size_check"),
        ("23505", "blobs_pkey"),
        ("23503", "blobs_account_id_fkey"),
        ("23505", "blob_gc_pkey"),
        ("23503", "blob_gc_blob_id_account_id_fkey"),
        ("23514", "blob_gc_reason_check"),
    ];
    assert_eq!(
        refused,
        expected.map(|(code, constraint)| (code.to_owned(), constraint.to_owned()))
    );
    drop(conn);
    fixture.finish().await;
}

#[tokio::test]
async fn the_api_role_has_dml_and_cannot_alter_the_tables() {
    // Arrange
    let fixture = Fixture::new().await;
    let (account_id, blob_id) = (Uuid::new_v4(), Uuid::new_v4());
    let mut conn = fixture.owner_conn().await;
    account(&mut conn, account_id).await;
    drop(conn);

    // Act
    let dml = fixture
        .api
        .run(Scope::Account(account_id), async |tx| {
            sqlx::query(
                "INSERT INTO blobs (id, account_id, state, wrapped_key, master_key_id, created_at) \
                 VALUES ($1, $2, 'uploading', '\\x00', 1, 'epoch'::timestamptz)",
            )
            .bind(blob_id)
            .bind(account_id)
            .execute(tx.conn())
            .await?;
            sqlx::query("UPDATE blobs SET state = 'committed', size = 5 WHERE id = $1")
                .bind(blob_id)
                .execute(tx.conn())
                .await?;
            let size: i64 = sqlx::query_scalar("SELECT size FROM blobs WHERE id = $1")
                .bind(blob_id)
                .fetch_one(tx.conn())
                .await?;
            sqlx::query("INSERT INTO blob_gc (blob_id, account_id, due_at, reason) VALUES ($1, $2, 'epoch'::timestamptz, 'replaced')")
                .bind(blob_id)
                .bind(account_id)
                .execute(tx.conn())
                .await?;
            sqlx::query("DELETE FROM blob_gc WHERE blob_id = $1")
                .bind(blob_id)
                .execute(tx.conn())
                .await?;
            sqlx::query("DELETE FROM blobs WHERE id = $1")
                .bind(blob_id)
                .execute(tx.conn())
                .await?;
            Ok::<_, sqlx::Error>(size)
        })
        .await;
    let mut ddl = Vec::new();
    for statement in [
        "ALTER TABLE blobs ADD COLUMN intruder int",
        "ALTER TABLE blob_gc DROP COLUMN reason",
        "DROP TABLE blob_gc",
        "ALTER TABLE blobs DISABLE ROW LEVEL SECURITY",
        "TRUNCATE blob_gc",
        "CREATE INDEX blobs_extra_idx ON blobs (created_at)",
    ] {
        ddl.push(
            fixture
                .api
                .run(Scope::Account(account_id), async |tx| {
                    sqlx::raw_sql(statement)
                        .execute(tx.conn())
                        .await
                        .map_err(DbError::from)
                })
                .await,
        );
    }

    // Assert
    assert!(matches!(dml, Ok(5)), "{dml:?}");
    for (index, result) in ddl.iter().enumerate() {
        assert!(
            matches!(result, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
            "statement {index}: {result:?}"
        );
    }
    fixture.finish().await;
}
