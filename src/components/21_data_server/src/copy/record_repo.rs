//! The one statement of the copy engine on a data server: a file's record (its stored size and wrapped key) from the
//! data server's read-only replica of the main database, which 04 checks a candidate against, with its account and
//! whether it is a preview, thumbnail or transcode (a `derived` row names it, or it is queued `derived_removed`) for
//! the owners files of the removals (D23). It only reads; the
//! data server never writes to its replica. `blobs` spans every account, so the read runs in system scope, in one
//! short transaction held across nothing else.

use contracts::BlobRef;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

use crate::removal::owners::Kind;

/// A record a copy may be checked against: a committed or retained file with a known size.
const RECORD: &str = "SELECT b.size, b.wrapped_key, b.master_key_id, b.account_id, \
     (EXISTS (SELECT 1 FROM derived d WHERE d.blob_id = b.id) \
     OR EXISTS (SELECT 1 FROM blob_gc g WHERE g.blob_id = b.id AND g.reason = 'derived_removed')) \
     FROM blobs b WHERE b.id = $1 AND b.size IS NOT NULL AND b.state IN ('committed', 'gc_pending')";

/// A file's record with the account that owns it and its kind.
pub(super) struct Record {
    pub blob: BlobRef,
    pub account_id: Uuid,
    pub kind: Kind,
}

/// `None` when the replica has no such record (yet, or no longer).
pub(super) async fn record(
    replica: &Db,
    blob_id: Uuid,
) -> Result<Option<Record>, RunError<DbError>> {
    let row: Option<(i64, Vec<u8>, i16, Uuid, bool)> = replica
        .run_system("data_server_copy_record", async |tx| {
            sqlx::query_as(RECORD)
                .bind(blob_id)
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(row.map(
        |(size, wrapped_key, master_key_id, account_id, derived)| Record {
            blob: BlobRef {
                blob_id,
                size,
                wrapped_key,
                master_key_id,
            },
            account_id,
            kind: if derived { Kind::Derived } else { Kind::User },
        },
    ))
}
