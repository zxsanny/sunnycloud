//! What the lent computers can take and what already lies only there. One short transaction in system scope.

use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

/// Computers whose space counts: in service with an active owner, and heard from in at least nine of ten full hours of the
/// last week, or of its life when younger, which is a day at least. `$2` is the running hour, which does not count.
const COMPUTERS: &str = "SELECT m.account_id, LEAST(m.limit_bytes::numeric, m.used_bytes::numeric + m.free_bytes)::bigint \
     FROM storage_machines m JOIN accounts o ON o.id = m.account_id AND o.state = 'active' \
     CROSS JOIN LATERAL (SELECT LEAST(168, $2 - floor(extract(epoch FROM m.joined_at) / 3600)::bigint) AS hours) life \
     WHERE m.state = 'joined' AND m.epoch_at_join >= $1 AND m.limit_bytes IS NOT NULL AND m.used_bytes IS NOT NULL \
     AND m.free_bytes IS NOT NULL AND life.hours >= 24 \
     AND 10 * (SELECT count(*) FROM storage_machine_hours h WHERE h.machine_id = m.id \
     AND h.hour >= $2 - life.hours AND h.hour < $2) >= 9 * life.hours";

const MOVED_OUT: &str = "SELECT count(*), LEAST(COALESCE(sum(size), 0), 9223372036854775807)::bigint FROM blobs WHERE moved_out_at IS NOT NULL";

const FORGET_HOURS: &str = "DELETE FROM storage_machine_hours WHERE hour < $1 - 168";

pub(crate) struct Lent {
    /// Owner and the bytes one of their computers takes in all.
    pub computers: Vec<(Uuid, i64)>,
    /// Bytes of the files that exist only on lent computers.
    pub moved_out: i64,
    pub moved_files: i64,
}

fn hour(at: Timestamp) -> i64 {
    at.as_unix_micros() / 3_600_000_000
}

pub(crate) async fn lent(db: &Db, epoch: i64, now: Timestamp) -> Result<Lent, RunError<DbError>> {
    db.run_system("storage_pool", async |tx| {
        let computers = sqlx::query_as(COMPUTERS)
            .bind(epoch)
            .bind(hour(now))
            .fetch_all(tx.conn())
            .await?;
        let (moved_files, moved_out) = sqlx::query_as(MOVED_OUT).fetch_one(tx.conn()).await?;
        Ok::<_, DbError>(Lent {
            computers,
            moved_out,
            moved_files,
        })
    })
    .await
}

/// Hours older than the week that is looked at.
pub(super) async fn forget_hours(db: &Db, now: Timestamp) -> Result<(), RunError<DbError>> {
    db.run_system("storage_hours_forget", async |tx| {
        sqlx::query(FORGET_HOURS)
            .bind(hour(now))
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}
