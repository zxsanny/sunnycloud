//! The statement that clears the unavailable mark of a blob whose file passes its check again (main server only; a
//! data server's database is a read-only copy). One short transaction in system scope, after the file work.

use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// Only a committed row's mark is cleared: the mark is only ever set on committed rows (reader, scrub).
const CLEAR: &str = "UPDATE blobs SET unavailable_at = NULL \
     WHERE id = $1 AND state = 'committed' AND unavailable_at IS NOT NULL";

pub(super) async fn clear_unavailable(db: &Db, blob_id: Uuid) -> Result<(), RunError<DbError>> {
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
