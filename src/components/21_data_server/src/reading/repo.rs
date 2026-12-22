//! The statements of reading from lent computers. Files of every account lie there, so they run in system scope (ADR-014).

use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// Among the connected computers `$2`: in service with an active owner, or removed and not yet empty. Proven copies first,
/// then the one proven last.
const HOLDERS: &str = "SELECT c.machine_id FROM storage_copies c JOIN storage_machines m ON m.id = c.machine_id \
     LEFT JOIN accounts a ON a.id = m.account_id \
     WHERE c.blob_id = $1 AND c.machine_id = ANY($2) AND c.claimed_at IS NOT NULL AND c.erase_ordered_at IS NULL \
     AND (m.state = 'removed' OR (m.state = 'joined' AND m.epoch_at_join >= $3 AND a.state = 'active')) \
     ORDER BY c.proven_at DESC NULLS LAST, c.machine_id";

const END_PROOF: &str = "UPDATE storage_copies SET proven_at = NULL, proven_for = NULL WHERE machine_id = $1 AND blob_id = $2";

pub(super) async fn holders(
    db: &Db,
    blob_id: Uuid,
    connected: &[Uuid],
    epoch: i64,
) -> Result<Vec<Uuid>, RunError<DbError>> {
    db.run_system("storage_holders", async |tx| {
        sqlx::query_scalar(HOLDERS)
            .bind(blob_id)
            .bind(connected)
            .bind(epoch)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn end_proof(
    db: &Db,
    machine_id: Uuid,
    blob_id: Uuid,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_wrong", async |tx| {
        sqlx::query(END_PROOF)
            .bind(machine_id)
            .bind(blob_id)
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}
