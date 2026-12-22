//! The statements of the copy source on the main server. `data_servers` admits system scope only and the wanted
//! list spans every account, so each call is one short transaction in system scope, never held across file I/O.
//!
//! A file is wanted when its row is `committed`, or `gc_pending` for a replacement or a deletion (kept for the
//! retention time). An upload in progress, a blob whose account or derived row was removed (collected at once) and a
//! row without a size are not. Only an enrolled data server is answered.
//!
//! Repairs (AZ-4515): a file needs repair when its row is `committed` and marked unavailable (the reader or the scrub
//! found it damaged or missing). The mark is only ever set on committed rows, and an upload or a file being collected
//! is never committed, so neither is listed nor taken (AC-6). A moved file that is wanted back (`storage_returns`, AZ-4747)
//! is taken the same way.

use contracts::BlobRef;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// One page of wanted files after `$2` in id order, for the enrolled data server `$1`. `main_holds` is false while
/// the main server's own file is marked unavailable (damaged or missing): it cannot hand that file out.
const WANTED: &str = "SELECT b.id, b.master_key_id, b.unavailable_at IS NULL FROM blobs b \
     WHERE EXISTS (SELECT 1 FROM data_servers d WHERE d.id = $1 AND d.state = 'enrolled') \
     AND ($2::uuid IS NULL OR b.id > $2) AND b.size IS NOT NULL \
     AND NOT EXISTS (SELECT 1 FROM accounts a WHERE a.id = b.account_id AND a.state = 'deleting') \
     AND (b.state = 'committed' OR (b.state = 'gc_pending' AND EXISTS (SELECT 1 FROM blob_gc g \
     WHERE g.blob_id = b.id AND g.reason IN ('replaced', 'deleted')))) \
     ORDER BY b.id LIMIT $3";

/// Whether the enrolled data server `$1` may be handed the stored bytes of `$2`: a wanted file whose main copy is not
/// marked unavailable.
const HANDOUT: &str = "SELECT EXISTS (SELECT 1 FROM blobs b \
     WHERE b.id = $2 AND b.size IS NOT NULL AND b.unavailable_at IS NULL \
     AND EXISTS (SELECT 1 FROM data_servers d WHERE d.id = $1 AND d.state = 'enrolled') \
     AND NOT EXISTS (SELECT 1 FROM accounts a WHERE a.id = b.account_id AND a.state = 'deleting') \
     AND (b.state = 'committed' OR (b.state = 'gc_pending' AND EXISTS (SELECT 1 FROM blob_gc g \
     WHERE g.blob_id = b.id AND g.reason IN ('replaced', 'deleted')))))";

/// One page of the files the enrolled data server `$1` can repair after `$2` in id order.
const NEEDS: &str = "SELECT b.id, b.master_key_id FROM blobs b \
     WHERE EXISTS (SELECT 1 FROM data_servers d WHERE d.id = $1 AND d.state = 'enrolled') \
     AND ($2::uuid IS NULL OR b.id > $2) AND b.size IS NOT NULL \
     AND ((b.state = 'committed' AND b.unavailable_at IS NOT NULL) \
     OR EXISTS (SELECT 1 FROM storage_returns r WHERE r.blob_id = b.id)) \
     ORDER BY b.id LIMIT $3";

/// The record a repair of `$2` offered by the enrolled data server `$1` is checked against, while the file still
/// needs repair.
const REPAIRABLE: &str = "SELECT b.size, b.wrapped_key, b.master_key_id FROM blobs b \
     WHERE b.id = $2 AND b.size IS NOT NULL AND ((b.state = 'committed' AND b.unavailable_at IS NOT NULL) \
     OR EXISTS (SELECT 1 FROM storage_returns r WHERE r.blob_id = b.id)) \
     AND EXISTS (SELECT 1 FROM data_servers d WHERE d.id = $1 AND d.state = 'enrolled')";

/// The same for the lent computer `$1` (AZ-4744): with a copy that is not ordered erased. A removed computer gives files back before
/// it erases (AZ-4747).
const REPAIRABLE_BY_LENT: &str = "SELECT b.size, b.wrapped_key, b.master_key_id FROM blobs b \
     WHERE b.id = $2 AND b.size IS NOT NULL AND ((b.state = 'committed' AND b.unavailable_at IS NOT NULL) \
     OR EXISTS (SELECT 1 FROM storage_returns r WHERE r.blob_id = b.id)) \
     AND EXISTS (SELECT 1 FROM storage_copies c JOIN storage_machines m ON m.id = c.machine_id \
     WHERE m.id = $1 AND m.state <> 'waiting_for_join' AND c.blob_id = b.id AND c.claimed_at IS NOT NULL \
     AND c.erase_ordered_at IS NULL)";

/// Whose offer a repair is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SenderKind {
    DataServer,
    LentComputer,
}

/// One wanted row: blob id, master key id, whether the main server can hand it out.
pub(super) type WantedRow = (Uuid, i16, bool);

pub(super) async fn wanted(
    db: &Db,
    data_server_id: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<WantedRow>, RunError<DbError>> {
    db.run_system("data_server_copy_wanted", async |tx| {
        sqlx::query_as(WANTED)
            .bind(data_server_id)
            .bind(after)
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn may_hand_out(
    db: &Db,
    data_server_id: Uuid,
    blob_id: Uuid,
) -> Result<bool, RunError<DbError>> {
    db.run_system("data_server_copy_handout", async |tx| {
        sqlx::query_scalar(HANDOUT)
            .bind(data_server_id)
            .bind(blob_id)
            .fetch_one(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn needs(
    db: &Db,
    data_server_id: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<(Uuid, i16)>, RunError<DbError>> {
    db.run_system("data_server_repair_needs", async |tx| {
        sqlx::query_as(NEEDS)
            .bind(data_server_id)
            .bind(after)
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// The record of `blob_id` when the sender may repair it and the file needs repair; `None` otherwise.
pub(super) async fn repairable(
    db: &Db,
    kind: SenderKind,
    sender_id: Uuid,
    blob_id: Uuid,
) -> Result<Option<BlobRef>, RunError<DbError>> {
    let statement = match kind {
        SenderKind::DataServer => REPAIRABLE,
        SenderKind::LentComputer => REPAIRABLE_BY_LENT,
    };
    let row: Option<(i64, Vec<u8>, i16)> = db
        .run_system("data_server_repair_record", async |tx| {
            sqlx::query_as(statement)
                .bind(sender_id)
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
