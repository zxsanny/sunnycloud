//! The statements of files that moved out. Moving works across accounts, so they run in system scope (ADR-014); none spans
//! a file operation.

use contracts::BlobRef;
use sc_db::{Db, DbError, DbTx, RunError};
use uuid::Uuid;

const MARK: &str = "UPDATE blobs SET moved_out_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE id = $1 AND state = 'committed' AND unavailable_at IS NULL AND moved_out_at IS NULL";

const UNMARK: &str = "UPDATE blobs SET moved_out_at = NULL WHERE id = $1";

const IS_MARKED: &str =
    "SELECT EXISTS (SELECT 1 FROM blobs WHERE id = $1 AND moved_out_at IS NOT NULL)";

const RECORD: &str = "SELECT id, size, wrapped_key, master_key_id, moved_out_at IS NOT NULL FROM blobs \
     WHERE id = $1 AND state = 'committed' AND size IS NOT NULL AND wrapped_key IS NOT NULL \
     AND master_key_id IS NOT NULL";

const MARK_ABSENT: &str = "UPDATE blobs SET unavailable_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' \
     WHERE id = ANY($1) AND state = 'committed' AND unavailable_at IS NULL AND moved_out_at IS NULL";

const PAGE: &str = "SELECT id FROM blobs WHERE moved_out_at IS NOT NULL \
     AND ($1::uuid IS NULL OR id > $1) ORDER BY id LIMIT $2";

/// In the caller's transaction, which runs in system scope.
pub(super) async fn mark(tx: &mut DbTx, id: Uuid, at_micros: i64) -> Result<bool, DbError> {
    let done = sqlx::query(MARK)
        .bind(id)
        .bind(at_micros)
        .execute(tx.conn())
        .await?;
    Ok(done.rows_affected() == 1)
}

pub(super) async fn unmark(db: &Db, id: Uuid) -> Result<(), RunError<DbError>> {
    db.run_system("blob_moved_out_back", async |tx| {
        sqlx::query(UNMARK)
            .bind(id)
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}

pub(crate) async fn is_marked(db: &Db, id: Uuid) -> Result<bool, RunError<DbError>> {
    db.run_system("blob_moved_out_check", async |tx| {
        sqlx::query_scalar(IS_MARKED)
            .bind(id)
            .fetch_one(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// What it takes to verify a committed file, and whether it moved out.
pub(crate) async fn record(
    db: &Db,
    id: Uuid,
) -> Result<Option<(BlobRef, bool)>, RunError<DbError>> {
    let row: Option<(Uuid, i64, Vec<u8>, i16, bool)> = db
        .run_system("blob_moved_out_record", async |tx| {
            sqlx::query_as(RECORD)
                .bind(id)
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(
        row.map(|(blob_id, size, wrapped_key, master_key_id, moved_out)| {
            let blob = BlobRef {
                blob_id,
                size,
                wrapped_key,
                master_key_id,
            };
            (blob, moved_out)
        }),
    )
}

pub(super) async fn mark_absent(
    db: &Db,
    ids: &[Uuid],
    at_micros: i64,
) -> Result<u64, RunError<DbError>> {
    db.run_system("blob_absent_mark", async |tx| {
        sqlx::query(MARK_ABSENT)
            .bind(ids)
            .bind(at_micros)
            .execute(tx.conn())
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn marked_page(
    db: &Db,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Uuid>, RunError<DbError>> {
    db.run_system("blob_moved_out_page", async |tx| {
        sqlx::query_scalar(PAGE)
            .bind(after)
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}
