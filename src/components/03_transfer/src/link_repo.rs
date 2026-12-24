//! The `upload_sessions` statements about all unfinished uploads of an upload link (`created_by` is the link).

use contracts::OpenUploads;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use uuid::Uuid;

// The unfinished uploads of one link, large and staged, expired ones included: they hold their space until reaped.
const OPEN_OF: &str = "SELECT coalesce(sum(reserved_bytes), 0)::bigint, count(*) FROM upload_sessions \
     WHERE account_id = $1 AND created_by = $2 AND committed_revision_id IS NULL";

const EXPIRE_OPEN_OF: &str = "UPDATE upload_sessions \
     SET expires_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     WHERE account_id = $1 AND created_by = $2 AND committed_revision_id IS NULL \
     AND expires_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond'";

pub(crate) async fn open_of(
    tx: &mut DbTx,
    account: Uuid,
    link: Uuid,
) -> Result<OpenUploads, DbError> {
    let (bytes, files): (i64, i64) = sqlx::query_as(OPEN_OF)
        .bind(account)
        .bind(link)
        .fetch_one(tx.conn())
        .await?;
    Ok(OpenUploads { bytes, files })
}

/// The reaper settles the rows on its next cycle, as any expired one.
pub(crate) async fn expire_open_of(
    tx: &mut DbTx,
    account: Uuid,
    link: Uuid,
    now: Timestamp,
) -> Result<(), DbError> {
    sqlx::query(EXPIRE_OPEN_OF)
        .bind(account)
        .bind(link)
        .bind(now.as_unix_micros())
        .execute(tx.conn())
        .await?;
    Ok(())
}
