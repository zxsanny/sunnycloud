//! The statements of files that leave the main disk (AZ-4750) and of the weekly check of those that left (AZ-4749). Short
//! transactions in system scope; none is held while a computer is read or a file deleted.

use contracts::{BlobRegistryError, MovedFiles};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use sqlx::FromRow;
use uuid::Uuid;

use super::good_repo::{Good, good_owners};
use super::repo::at;

/// A move ends after its time, or when the file may not leave any more.
const DROP_STALE: &str = concat!(
    "DELETE FROM storage_moves v WHERE v.expires_at <= ",
    at!("$1"),
    " OR NOT EXISTS (SELECT 1 FROM blobs b JOIN accounts a ON a.id = b.account_id AND a.state <> 'deleting' WHERE b.id = v.blob_id \
     AND b.state = 'committed' AND b.unavailable_at IS NULL AND b.moved_out_at IS NULL)"
);

const UNDER_WAY: &str =
    "SELECT LEAST(COALESCE(sum(stored_len), 0), 9223372036854775807)::bigint FROM storage_moves";

/// Only computers that can be read now count: others could not let the file go, and it would hold up the rest. Previews and
/// thumbnails stay: they are what a list of files shows while no lent computer is on.
const CANDIDATES: &str = concat!(
    "SELECT b.id, b.size \
     FROM blobs b JOIN accounts a ON a.id = b.account_id AND a.state <> 'deleting' \
     WHERE b.state = 'committed' AND b.unavailable_at IS NULL AND b.moved_out_at IS NULL AND b.size IS NOT NULL \
     AND b.created_at < ",
    at!("$4"),
    " AND NOT EXISTS (SELECT 1 FROM derived d WHERE d.blob_id = b.id) \
     AND NOT EXISTS (SELECT 1 FROM storage_moves v WHERE v.blob_id = b.id) AND ",
    good_owners!("b.id", "$1", "$2", "$3", " AND gc.machine_id = ANY($6)"),
    " >= 2 ORDER BY b.size DESC, b.id LIMIT $5"
);

const BEGIN: &str = concat!(
    "INSERT INTO storage_moves (id, blob_id, stored_len, expires_at) SELECT n.id, n.blob_id, n.stored_len, ",
    at!("$4"),
    " FROM unnest($1::uuid[], $2::uuid[], $3::bigint[]) AS n (id, blob_id, stored_len) ON CONFLICT (blob_id) DO NOTHING"
);

/// Moves whose question at least two people's computers answered rightly, with those computers.
const READY: &str = concat!(
    "SELECT v.id AS move_id, v.blob_id, ARRAY(SELECT c.machine_id FROM storage_copies c WHERE c.blob_id = v.blob_id \
     AND c.proven_for = v.id ORDER BY c.machine_id) AS machines FROM storage_moves v WHERE ",
    good_owners!("v.blob_id", "$1", "$2", "$3", " AND gc.proven_for = v.id"),
    " >= 2 ORDER BY v.stored_len DESC, v.blob_id LIMIT $4"
);

/// Nobody removes one of the computers, or closes their owner's account, until the mark is committed. In the order in which
/// those do it.
const LOCK_OWNERS: &str = "SELECT o.id FROM accounts o WHERE o.id IN (SELECT m.account_id FROM storage_machines m \
     WHERE m.id = ANY($1)) ORDER BY o.id FOR SHARE";
const LOCK_MACHINES: &str =
    "SELECT id FROM storage_machines WHERE id = ANY($1) ORDER BY id FOR SHARE";

/// Then the file and its copies: neither changes until the mark is committed.
const LOCK_FILE: &str = "SELECT id FROM blobs WHERE id = $1 FOR UPDATE";
const LOCK_COPIES: &str =
    "SELECT machine_id FROM storage_copies WHERE blob_id = $1 ORDER BY machine_id FOR SHARE";

const MAY_LEAVE: &str = concat!(
    "SELECT EXISTS (SELECT 1 FROM storage_moves v WHERE v.id = $4 AND v.blob_id = $5 AND ",
    good_owners!(
        "v.blob_id",
        "$1",
        "$2",
        "$3",
        " AND gc.proven_for = v.id AND gc.machine_id = ANY($6)"
    ),
    " >= 2)"
);

const END: &str = "DELETE FROM storage_moves WHERE id = $1";

/// Of the computers that can be read now, one copy of each in turn and in an order that changes, so that a slow computer never
/// holds up the others for long.
const DUE_CHECKS: &str = concat!(
    "SELECT d.machine_id, d.blob_id FROM (SELECT c.machine_id, c.blob_id, \
     row_number() OVER (PARTITION BY c.machine_id ORDER BY c.proven_at, c.blob_id) AS turn FROM storage_copies c JOIN blobs b ON b.id = c.blob_id AND b.moved_out_at IS NOT NULL \
     JOIN storage_machines m ON m.id = c.machine_id AND m.state = 'joined' \
     WHERE c.claimed_at IS NOT NULL AND c.erase_ordered_at IS NULL AND c.proven_at <= ",
    at!("$1"),
    " AND c.machine_id = ANY($3)) d ORDER BY d.turn, md5(d.machine_id::text || $1::text) LIMIT $2"
);

/// Not when the proof ended while the pieces were read.
const RENEW: &str = concat!(
    "UPDATE storage_copies SET proven_at = ",
    at!("$3"),
    " WHERE machine_id = $1 AND blob_id = $2 AND proven_at IS NOT NULL AND erase_ordered_at IS NULL"
);

pub(super) async fn drop_stale(db: &Db, now: Timestamp) -> Result<(), RunError<DbError>> {
    db.run_system("storage_moves_stale", async |tx| {
        sqlx::query(DROP_STALE)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn under_way(db: &Db) -> Result<i64, RunError<DbError>> {
    db.run_system("storage_moves_under_way", async |tx| {
        sqlx::query_scalar(UNDER_WAY)
            .fetch_one(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// The largest files created before `created_before` with good copies of two people on `readable` computers, and their sizes.
pub(super) async fn candidates(
    db: &Db,
    good: Good,
    created_before: Timestamp,
    readable: &[Uuid],
    limit: i64,
) -> Result<Vec<(Uuid, i64)>, RunError<DbError>> {
    db.run_system("storage_moves_candidates", async |tx| {
        sqlx::query_as(CANDIDATES)
            .bind(good.epoch)
            .bind(good.heard_after.as_unix_micros())
            .bind(good.proven_after.as_unix_micros())
            .bind(created_before.as_unix_micros())
            .bind(limit)
            .bind(readable)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// New moves: id, file, stored length.
#[derive(Default)]
pub(super) struct NewMove {
    pub ids: Vec<Uuid>,
    pub blobs: Vec<Uuid>,
    pub lens: Vec<i64>,
}

pub(super) async fn begin(
    db: &Db,
    new: &NewMove,
    expires_at: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_moves_begin", async |tx| {
        sqlx::query(BEGIN)
            .bind(new.ids.as_slice())
            .bind(new.blobs.as_slice())
            .bind(new.lens.as_slice())
            .bind(expires_at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}

#[derive(FromRow)]
pub(super) struct ReadyRow {
    pub move_id: Uuid,
    pub blob_id: Uuid,
    pub machines: Vec<Uuid>,
}

pub(super) async fn ready(
    db: &Db,
    good: Good,
    limit: i64,
) -> Result<Vec<ReadyRow>, RunError<DbError>> {
    db.run_system("storage_moves_ready", async |tx| {
        sqlx::query_as(READY)
            .bind(good.epoch)
            .bind(good.heard_after.as_unix_micros())
            .bind(good.proven_after.as_unix_micros())
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// A file about to leave and the computers that just handed out pieces of it.
pub(super) struct Leaving<'a> {
    pub move_id: Uuid,
    pub blob_id: Uuid,
    pub readable: &'a [Uuid],
}

#[derive(Debug, thiserror::Error)]
pub(super) enum LeaveError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("file not marked")]
    Mark(#[from] BlobRegistryError),
}

/// Checks everything again and marks the file in one transaction. `false`: something changed and the file stays.
pub(super) async fn leave(
    db: &Db,
    moved: &dyn MovedFiles,
    good: Good,
    leaving: &Leaving<'_>,
    now: Timestamp,
) -> Result<bool, RunError<LeaveError>> {
    db.run_system("storage_move_leave", async |tx| {
        for lock in [LOCK_OWNERS, LOCK_MACHINES] {
            sqlx::query(lock)
                .bind(leaving.readable)
                .fetch_all(tx.conn())
                .await
                .map_err(DbError::from)?;
        }
        for lock in [LOCK_FILE, LOCK_COPIES] {
            sqlx::query(lock)
                .bind(leaving.blob_id)
                .fetch_all(tx.conn())
                .await
                .map_err(DbError::from)?;
        }
        let may_leave: bool = sqlx::query_scalar(MAY_LEAVE)
            .bind(good.epoch)
            .bind(good.heard_after.as_unix_micros())
            .bind(good.proven_after.as_unix_micros())
            .bind(leaving.move_id)
            .bind(leaving.blob_id)
            .bind(leaving.readable)
            .fetch_one(tx.conn())
            .await
            .map_err(DbError::from)?;
        if !may_leave || !moved.mark_in_tx(tx, leaving.blob_id, now).await? {
            return Ok(false);
        }
        sqlx::query(END)
            .bind(leaving.move_id)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok(true)
    })
    .await
}

/// Copies (computer, file) of moved files last proven at `proven_before` or earlier.
pub(super) async fn due_checks(
    db: &Db,
    proven_before: Timestamp,
    readable: &[Uuid],
    limit: i64,
) -> Result<Vec<(Uuid, Uuid)>, RunError<DbError>> {
    db.run_system("storage_copies_due", async |tx| {
        sqlx::query_as(DUE_CHECKS)
            .bind(proven_before.as_unix_micros())
            .bind(limit)
            .bind(readable)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn renew_proof(
    db: &Db,
    (machine_id, blob_id): (Uuid, Uuid),
    now: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_renew", async |tx| {
        sqlx::query(RENEW)
            .bind(machine_id)
            .bind(blob_id)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}
