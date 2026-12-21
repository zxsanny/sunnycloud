//! The statements of the copy engine on a data server: a file's record (its stored size and wrapped key) from the
//! data server's read-only replica of the main database, which 04 checks a candidate against, with its account and
//! whether it is a preview, thumbnail or transcode (a `derived` row names it, or it is queued `derived_removed`) for
//! the owners files of the removals (D23). It only reads; the
//! data server never writes to its replica. `blobs` spans every account, so the read runs in system scope, in one
//! short transaction held across nothing else. The self-check and the repair step (AZ-4515) read the same record,
//! but only of a file the main server keeps: a file being collected at once is never checked or offered (AC-6).

use contracts::BlobRef;
use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

use crate::removal::owners::Kind;

/// A record a copy may be checked against: a committed or retained file with a known size.
const RECORD: &str = "SELECT b.size, b.wrapped_key, b.master_key_id, b.account_id, \
     (EXISTS (SELECT 1 FROM derived d WHERE d.blob_id = b.id) \
     OR EXISTS (SELECT 1 FROM blob_gc g WHERE g.blob_id = b.id AND g.reason = 'derived_removed')), \
     (EXTRACT(EPOCH FROM b.created_at) * 1000000)::bigint \
     FROM blobs b WHERE b.id = $1 AND b.size IS NOT NULL AND b.state IN ('committed', 'gc_pending')";

/// The same record, only while the main server keeps the file: committed, or kept for its retention time after a
/// replacement or a deletion.
const KEPT: &str = "SELECT b.size, b.wrapped_key, b.master_key_id, b.account_id, \
     (EXISTS (SELECT 1 FROM derived d WHERE d.blob_id = b.id) \
     OR EXISTS (SELECT 1 FROM blob_gc g WHERE g.blob_id = b.id AND g.reason = 'derived_removed')), \
     (EXTRACT(EPOCH FROM b.created_at) * 1000000)::bigint \
     FROM blobs b WHERE b.id = $1 AND b.size IS NOT NULL AND (b.state = 'committed' \
     OR (b.state = 'gc_pending' AND EXISTS (SELECT 1 FROM blob_gc g \
     WHERE g.blob_id = b.id AND g.reason IN ('replaced', 'deleted'))))";

/// A file's record with the account that owns it and its kind.
pub(super) struct Record {
    pub blob: BlobRef,
    pub account_id: Uuid,
    pub kind: Kind,
    /// When the main server first recorded the file, on its clock: how long a missing copy has waited (AZ-4520).
    pub created_at: Timestamp,
}

/// `None` when the replica has no such record (yet, or no longer).
pub(super) async fn record(
    replica: &Db,
    blob_id: Uuid,
) -> Result<Option<Record>, RunError<DbError>> {
    read(replica, RECORD, blob_id).await
}

/// `None` when the replica has no record, or the file is not kept (being collected at once).
pub(super) async fn kept_record(
    replica: &Db,
    blob_id: Uuid,
) -> Result<Option<Record>, RunError<DbError>> {
    read(replica, KEPT, blob_id).await
}

async fn read(
    replica: &Db,
    statement: &'static str,
    blob_id: Uuid,
) -> Result<Option<Record>, RunError<DbError>> {
    let row: Option<(i64, Vec<u8>, i16, Uuid, bool, i64)> = replica
        .run_system("data_server_copy_record", async |tx| {
            sqlx::query_as(statement)
                .bind(blob_id)
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(row.map(
        |(size, wrapped_key, master_key_id, account_id, derived, created_us)| Record {
            blob: BlobRef {
                blob_id,
                size,
                wrapped_key,
                master_key_id,
            },
            account_id,
            kind: if derived { Kind::Derived } else { Kind::User },
            created_at: Timestamp::from_unix_micros(created_us),
        },
    ))
}

/// The space limit an administrator set for this data server on the main server; `None` when there is none.
const SPACE_LIMIT: &str = "SELECT limit_bytes FROM server_space_limits WHERE data_server_id = $1";

pub(super) async fn space_limit(replica: &Db, id: Uuid) -> Result<Option<i64>, RunError<DbError>> {
    replica
        .run_system("data_server_space_limit", async |tx| {
            sqlx::query_scalar(SPACE_LIMIT)
                .bind(id)
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await
}
