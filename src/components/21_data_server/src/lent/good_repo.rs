//! Moved files and their copies (AZ-4747): how many people hold a good copy, which files are wanted back, and which files a
//! removed computer must give back before it erases. Short transactions in system scope.

use std::time::Duration;

use contracts::JanitorError;
use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use uuid::Uuid;

use super::repo::{FileRow, at, only_copies};
use crate::fault;

/// A copy counts while its computer was heard from within this time.
pub(super) const HEARD_WITHIN: Duration = Duration::from_secs(7 * 24 * 3600);

/// A proof of a moved file is renewed every week; one that could not be renewed for this long no longer counts.
const PROVEN_WITHIN: Duration = Duration::from_secs(30 * 24 * 3600);

/// How many people hold a good copy of a file: proven, staying, on a computer in service that was heard from.
/// `$epoch`, `$heard` and `$proven` are the parameters of [`Good`]; `$more` narrows the copies `gc` further.
macro_rules! good_owners {
    ($blob:literal, $epoch:literal, $heard:literal, $proven:literal) => {
        crate::lent::good_repo::good_owners!($blob, $epoch, $heard, $proven, "")
    };
    ($blob:literal, $epoch:literal, $heard:literal, $proven:literal, $more:literal) => {
        concat!(
            "(SELECT count(DISTINCT gm.account_id) FROM storage_copies gc \
             JOIN storage_machines gm ON gm.id = gc.machine_id AND gm.state = 'joined' \
             JOIN accounts go ON go.id = gm.account_id AND go.state = 'active' WHERE gc.blob_id = ",
            $blob,
            " AND gc.erase_ordered_at IS NULL AND NOT gc.leaving AND gm.epoch_at_join >= ",
            $epoch,
            " AND gm.last_contact_at > ",
            crate::lent::repo::at!($heard),
            " AND gc.proven_at > ",
            crate::lent::repo::at!($proven),
            $more,
            ")"
        )
    };
}
pub(super) use good_owners;

/// Files wanted back until they are here, or until enough good copies are back.
const DROP_RETURNS: &str = concat!(
    "DELETE FROM storage_returns r WHERE NOT EXISTS (SELECT 1 FROM blobs b WHERE b.id = r.blob_id \
     AND b.moved_out_at IS NOT NULL) OR ",
    good_owners!("r.blob_id", "$1", "$2", "$3"),
    " >= 2"
);

const WANT_BACK: &str = concat!(
    "INSERT INTO storage_returns (blob_id, wanted_at) SELECT b.id, ",
    at!("$4"),
    " FROM blobs b JOIN accounts a ON a.id = b.account_id AND a.state <> 'deleting' \
     WHERE b.moved_out_at IS NOT NULL AND ",
    good_owners!("b.id", "$1", "$2", "$3"),
    " < 2 ON CONFLICT (blob_id) DO NOTHING"
);

/// What a removed computer still holds that is not safe without it.
const NEEDED: &str = concat!(
    "SELECT c.blob_id, c.stored_len FROM storage_copies c JOIN blobs b ON b.id = c.blob_id AND ",
    only_copies!("b"),
    " JOIN accounts a ON a.id = b.account_id AND a.state <> 'deleting' \
     WHERE c.machine_id = $4 AND c.claimed_at IS NOT NULL AND c.erase_ordered_at IS NULL AND ",
    good_owners!("c.blob_id", "$1", "$2", "$3"),
    " < 2 ORDER BY c.blob_id LIMIT $5"
);

/// Files the main server believes to have, with a copy on the computer.
const BELIEVED: &str = "SELECT c.blob_id FROM storage_copies c JOIN blobs b ON b.id = c.blob_id AND b.state = 'committed' \
     AND b.moved_out_at IS NULL AND b.unavailable_at IS NULL WHERE c.machine_id = $1 AND c.claimed_at IS NOT NULL \
     AND c.erase_ordered_at IS NULL AND ($2::uuid IS NULL OR c.blob_id > $2) ORDER BY c.blob_id LIMIT $3";

/// What a good copy is measured against now.
#[derive(Clone, Copy)]
pub(super) struct Good {
    pub epoch: i64,
    pub heard_after: Timestamp,
    pub proven_after: Timestamp,
}

impl Good {
    pub fn at(now: Timestamp, epoch: i64) -> Option<Good> {
        Some(Good {
            epoch,
            heard_after: now.checked_sub(HEARD_WITHIN)?,
            proven_after: now.checked_sub(PROVEN_WITHIN)?,
        })
    }
}

/// Wants moved files back that fewer than two people hold. Returns how many are new.
pub(super) async fn want_back(
    db: &Db,
    good: Good,
    now: Timestamp,
) -> Result<u64, RunError<DbError>> {
    db.run_system("storage_returns", async |tx| {
        sqlx::query(DROP_RETURNS)
            .bind(good.epoch)
            .bind(good.heard_after.as_unix_micros())
            .bind(good.proven_after.as_unix_micros())
            .execute(tx.conn())
            .await?;
        let new = sqlx::query(WANT_BACK)
            .bind(good.epoch)
            .bind(good.heard_after.as_unix_micros())
            .bind(good.proven_after.as_unix_micros())
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await?;
        Ok::<_, DbError>(new.rows_affected())
    })
    .await
}

pub(super) async fn needed(
    db: &Db,
    machine_id: Uuid,
    good: Good,
    limit: i64,
) -> Result<Vec<FileRow>, RunError<DbError>> {
    db.run_system("storage_machine_leaving", async |tx| {
        sqlx::query_as(NEEDED)
            .bind(good.epoch)
            .bind(good.heard_after.as_unix_micros())
            .bind(good.proven_after.as_unix_micros())
            .bind(machine_id)
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn believed(
    db: &Db,
    machine_id: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Uuid>, RunError<DbError>> {
    db.run_system("storage_machine_leaving_files", async |tx| {
        sqlx::query_scalar(BELIEVED)
            .bind(machine_id)
            .bind(after)
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(super) fn out_of_range() -> JanitorError {
    JanitorError::Unexpected(fault::event("time out of range", None))
}
