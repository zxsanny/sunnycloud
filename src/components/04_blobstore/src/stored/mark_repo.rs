//! The statement that clears the marks (unavailable, moved out) of a blob whose file is here and passes its check (main server only; a
//! data server's database is a read-only copy). One short transaction in system scope, after the file work.

use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

const CLEAR: &str = "UPDATE blobs SET unavailable_at = NULL, moved_out_at = NULL \
     WHERE id = $1 AND state <> 'uploading' AND (unavailable_at IS NOT NULL OR moved_out_at IS NOT NULL)";

pub(super) async fn clear_marks(db: &Db, blob_id: Uuid) -> Result<(), RunError<DbError>> {
    db.run_system("blob_stored_mark_cleared", async |tx| {
        sqlx::query(CLEAR)
            .bind(blob_id)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(())
    })
    .await
}
