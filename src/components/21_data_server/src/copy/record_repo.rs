//! The one statement of the copy engine on a data server: a file's record (its stored size and wrapped key) from the
//! data server's read-only replica of the main database, which 04 checks a candidate against. It only reads; the
//! data server never writes to its replica. `blobs` spans every account, so the read runs in system scope, in one
//! short transaction held across nothing else.

use contracts::BlobRef;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// A record a copy may be checked against: a committed or retained file with a known size.
const RECORD: &str = "SELECT size, wrapped_key, master_key_id FROM blobs \
     WHERE id = $1 AND size IS NOT NULL AND state IN ('committed', 'gc_pending')";

/// `None` when the replica has no such record (yet, or no longer).
pub(super) async fn record(
    replica: &Db,
    blob_id: Uuid,
) -> Result<Option<BlobRef>, RunError<DbError>> {
    let row: Option<(i64, Vec<u8>, i16)> = replica
        .run_system("data_server_copy_record", async |tx| {
            sqlx::query_as(RECORD)
                .bind(blob_id)
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(row.map(|(size, wrapped_key, master_key_id)| BlobRef {
        blob_id,
        size,
        wrapped_key,
        master_key_id,
    }))
}
