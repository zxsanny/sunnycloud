//! The statements of the copy source on the main server. `data_servers` admits system scope only and the wanted
//! list spans every account, so each call is one short transaction in system scope, never held across file I/O.
//!
//! A file is wanted when its row is `committed`, or `gc_pending` for a replacement or a deletion (kept for the
//! retention time). An upload in progress, a blob whose account or derived row was removed (collected at once) and a
//! row without a size are not. Only an enrolled data server is answered.

use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// One page of wanted files after `$2` in id order, for the enrolled data server `$1`. `main_holds` is false while
/// the main server's own file is marked unavailable (damaged or missing): it cannot hand that file out.
const WANTED: &str = "SELECT b.id, b.master_key_id, b.unavailable_at IS NULL FROM blobs b \
     WHERE EXISTS (SELECT 1 FROM data_servers d WHERE d.id = $1 AND d.state = 'enrolled') \
     AND ($2::uuid IS NULL OR b.id > $2) AND b.size IS NOT NULL \
     AND (b.state = 'committed' OR (b.state = 'gc_pending' AND EXISTS (SELECT 1 FROM blob_gc g \
     WHERE g.blob_id = b.id AND g.reason IN ('replaced', 'deleted')))) \
     ORDER BY b.id LIMIT $3";

/// Whether the enrolled data server `$1` may be handed the stored bytes of `$2`: a wanted file whose main copy is not
/// marked unavailable.
const HANDOUT: &str = "SELECT EXISTS (SELECT 1 FROM blobs b \
     WHERE b.id = $2 AND b.size IS NOT NULL AND b.unavailable_at IS NULL \
     AND EXISTS (SELECT 1 FROM data_servers d WHERE d.id = $1 AND d.state = 'enrolled') \
     AND (b.state = 'committed' OR (b.state = 'gc_pending' AND EXISTS (SELECT 1 FROM blob_gc g \
     WHERE g.blob_id = b.id AND g.reason IN ('replaced', 'deleted')))))";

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
