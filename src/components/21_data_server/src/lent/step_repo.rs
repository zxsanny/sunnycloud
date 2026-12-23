//! The statements of the main server's own step over lent copies: where new copies go, which files are gone, what is
//! erased, and which answers wait. One short transaction in system scope each; none is held while a file is read.

use contracts::BlobRef;
use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError};
use sqlx::FromRow;
use uuid::Uuid;

use super::repo::{at, only_copies};

/// Computers that can be counted on, with the bytes their rows take and the bytes still on their way. The sums stop at
/// the largest `bigint`: a computer names the lengths of copies it brings along, and must not break this for the rest.
const LENDERS: &str = concat!(
    "SELECT m.id, m.account_id, m.limit_bytes, m.free_bytes, LEAST(COALESCE(sum(c.stored_len), 0), 9223372036854775807)::bigint AS booked, \
     LEAST(COALESCE(sum(c.stored_len) FILTER (WHERE c.claimed_at IS NULL), 0), 9223372036854775807)::bigint AS under_way \
     FROM storage_machines m JOIN accounts o ON o.id = m.account_id AND o.state = 'active' \
     LEFT JOIN storage_copies c ON c.machine_id = m.id \
     WHERE m.state = 'joined' AND m.epoch_at_join >= $1 AND m.limit_bytes IS NOT NULL AND m.free_bytes IS NOT NULL \
     AND m.last_contact_at > ",
    at!("$2"),
    " GROUP BY m.id"
);

/// Copies of a computer over its limit (its owner lowered it) that do not fit, unproven ones first. Copies that are all that
/// is left of their file are counted first and are never among them.
macro_rules! over_limit {
    () => {
        concat!(
            "(SELECT k.machine_id, k.blob_id, m.limit_bytes, b.id IS NOT NULL AS known, ",
            only_copies!("b"),
            " AS kept, sum(k.stored_len) OVER (PARTITION BY k.machine_id ORDER BY NOT ",
            only_copies!("b"),
            ", k.proven_at IS NULL, k.blob_id) AS running FROM storage_copies k \
             LEFT JOIN blobs b ON b.id = k.blob_id \
             JOIN storage_machines m ON m.id = k.machine_id AND m.state = 'joined' AND m.limit_bytes IS NOT NULL \
             WHERE k.erase_ordered_at IS NULL) f WHERE f.running > f.limit_bytes AND NOT f.kept"
        )
    };
}

const OVER: &str = concat!(
    "SELECT DISTINCT f.blob_id FROM ",
    over_limit!(),
    " AND f.known"
);

const SHRINK: &str = concat!(
    "UPDATE storage_copies c SET erase_ordered_at = ",
    at!("$1"),
    " FROM ",
    over_limit!(),
    " AND c.machine_id = f.machine_id AND c.blob_id = f.blob_id"
);

/// What [`SHRINK`] keeps although it is over the limit is `leaving`: it does not count, and goes when its file is back.
const LEAVE: &str = concat!(
    "UPDATE storage_copies c SET leaving = f.over FROM (SELECT k.machine_id, k.blob_id, ",
    only_copies!("b"),
    " AND sum(k.stored_len) FILTER (WHERE ",
    only_copies!("b"),
    ") OVER (PARTITION BY k.machine_id ORDER BY k.proven_at IS NULL, k.blob_id) > m.limit_bytes AS over \
     FROM storage_copies k JOIN blobs b ON b.id = k.blob_id \
     JOIN storage_machines m ON m.id = k.machine_id AND m.state = 'joined' AND m.limit_bytes IS NOT NULL \
     WHERE k.erase_ordered_at IS NULL) f \
     WHERE c.machine_id = f.machine_id AND c.blob_id = f.blob_id AND c.leaving <> f.over"
);

/// Users' files after `$1`, in id order, with every computer that has a row for them. Previews and thumbnails are made
/// again from the file, so they get no copy.
const PAGE: &str = "SELECT b.id, b.account_id, b.size, \
     ARRAY(SELECT c.machine_id FROM storage_copies c WHERE c.blob_id = b.id) AS present, \
     ARRAY(SELECT c.machine_id FROM storage_copies c WHERE c.blob_id = b.id AND c.erase_ordered_at IS NULL) AS kept, \
     (b.state = 'committed' AND b.moved_out_at IS NULL AND a.state <> 'deleting' \
     AND NOT EXISTS (SELECT 1 FROM derived d WHERE d.blob_id = b.id)) AS wanted \
     FROM blobs b JOIN accounts a ON a.id = b.account_id \
     WHERE ($1::uuid IS NULL OR b.id > $1) AND b.size IS NOT NULL ORDER BY b.id LIMIT $2";

const ASSIGN: &str = "INSERT INTO storage_copies (machine_id, blob_id, account_id, stored_len) \
     SELECT n.machine_id, n.blob_id, b.account_id, n.stored_len \
     FROM unnest($1::uuid[], $2::uuid[], $3::bigint[]) AS n (machine_id, blob_id, stored_len) \
     JOIN blobs b ON b.id = n.blob_id AND b.state = 'committed' \
     JOIN accounts a ON a.id = b.account_id AND a.state <> 'deleting' \
     ON CONFLICT (machine_id, blob_id) DO NOTHING";

const COPIES_PAGE: &str = "SELECT machine_id, blob_id FROM storage_copies \
     WHERE $1::uuid IS NULL OR (machine_id, blob_id) > ($1, $2) ORDER BY machine_id, blob_id LIMIT $3";

/// Starts the 30 days of a copy whose file the main server no longer has. A copy ordered erased already (a deleted
/// account's) is left alone, so deleting one account never looks like a mass deletion.
const MARK_GONE: &str = concat!(
    "UPDATE storage_copies c SET gone_at = ",
    at!("$3"),
    " FROM unnest($1::uuid[], $2::uuid[]) AS p (machine_id, blob_id) \
     WHERE c.machine_id = p.machine_id AND c.blob_id = p.blob_id AND c.gone_at IS NULL \
     AND c.erase_ordered_at IS NULL \
     AND NOT EXISTS (SELECT 1 FROM blobs b WHERE b.id = c.blob_id)"
);

/// A file that is back (an older database was restored) is no longer gone.
const MARK_BACK: &str = "UPDATE storage_copies c SET gone_at = NULL, gone_released = false, \
     account_id = b.account_id FROM unnest($1::uuid[], $2::uuid[]) AS p (machine_id, blob_id), blobs b \
     WHERE c.machine_id = p.machine_id AND c.blob_id = p.blob_id AND c.gone_at IS NOT NULL \
     AND c.erase_ordered_at IS NULL AND b.id = c.blob_id";

/// Stops erasing when `$3` files or more went within the time since `$2` (D69). Copies a computer brought along are
/// not counted: a computer must not be able to stop erasing for everybody.
const STOP: &str = concat!(
    "INSERT INTO storage_erase_stops (stopped_at) SELECT ",
    at!("$1"),
    " WHERE (SELECT count(DISTINCT blob_id) FROM storage_copies WHERE gone_at > ",
    at!("$2"),
    " AND account_id IS NOT NULL AND NOT gone_released) >= $3 ON CONFLICT (only_one) DO NOTHING"
);

const ERASE_DUE: &str = concat!(
    "UPDATE storage_copies SET erase_ordered_at = ",
    at!("$1"),
    " WHERE gone_at <= ",
    at!("$2"),
    " AND erase_ordered_at IS NULL AND NOT EXISTS (SELECT 1 FROM storage_erase_stops)"
);

const ERASE_ACCOUNT: &str = concat!(
    "UPDATE storage_copies SET erase_ordered_at = ",
    at!("$2"),
    " WHERE account_id = $1 AND erase_ordered_at IS NULL"
);

const STOPPED_AT: &str =
    "SELECT (extract(epoch FROM stopped_at) * 1000000)::bigint FROM storage_erase_stops";

const RELEASE_COPIES: &str =
    "UPDATE storage_copies SET gone_released = true WHERE gone_at IS NOT NULL";

const RELEASE_STOP: &str = "DELETE FROM storage_erase_stops";

/// Answers to check, oldest question first, with the record the main server's own file is read by.
const ANSWERED: &str = "SELECT q.id, q.machine_id, q.blob_id, q.question_key, q.answer, b.size, \
     b.wrapped_key, b.master_key_id FROM storage_questions q JOIN blobs b ON b.id = q.blob_id \
     AND b.state = 'committed' AND b.size IS NOT NULL WHERE q.answer IS NOT NULL ORDER BY q.asked_at, q.id LIMIT $1";

/// An answered question about a file that is no longer here can never be checked.
const DROP_UNCHECKABLE: &str = "DELETE FROM storage_questions q WHERE NOT EXISTS (SELECT 1 FROM blobs b \
     WHERE b.id = q.blob_id AND b.state = 'committed' AND b.size IS NOT NULL)";

const CLOSE_QUESTION: &str = "DELETE FROM storage_questions WHERE id = $1";

/// Counts only for a copy that has been held since before the question.
const PROVE: &str = concat!(
    "UPDATE storage_copies c SET proven_at = ",
    at!("$2"),
    ", proven_for = q.move_id FROM storage_questions q WHERE q.id = $1 AND c.machine_id = q.machine_id AND c.blob_id = q.blob_id \
     AND c.claimed_at <= q.asked_at"
);

const DISPROVE: &str = "UPDATE storage_copies c SET claimed_at = NULL, proven_at = NULL FROM storage_questions q \
     WHERE q.id = $1 AND c.machine_id = q.machine_id AND c.blob_id = q.blob_id";

#[derive(FromRow)]
pub(super) struct LenderRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub limit_bytes: i64,
    pub free_bytes: i64,
    pub booked: i64,
    pub under_way: i64,
}

/// Files with a copy that [`lenders`] is about to order erased for a limit.
pub(super) async fn over_limit(db: &Db) -> Result<Vec<Uuid>, RunError<DbError>> {
    db.run_system("storage_copy_over_limit", async |tx| {
        sqlx::query_scalar(OVER)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// Gives back what is over a limit, then lists the computers heard from after `heard_after`.
pub(super) async fn lenders(
    db: &Db,
    db_epoch: i64,
    heard_after: Timestamp,
    now: Timestamp,
) -> Result<Vec<LenderRow>, RunError<DbError>> {
    db.run_system("storage_copy_lenders", async |tx| {
        sqlx::query(SHRINK)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await?;
        sqlx::query(LEAVE).execute(tx.conn()).await?;
        sqlx::query_as(LENDERS)
            .bind(db_epoch)
            .bind(heard_after.as_unix_micros())
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

#[derive(FromRow)]
pub(super) struct PageRow {
    pub id: Uuid,
    pub size: i64,
    pub present: Vec<Uuid>,
    pub kept: Vec<Uuid>,
    pub wanted: bool,
}

pub(super) async fn page(
    db: &Db,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<PageRow>, RunError<DbError>> {
    db.run_system("storage_copy_files", async |tx| {
        sqlx::query_as(PAGE)
            .bind(after)
            .bind(limit)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

/// New rows: computer, file, stored length.
#[derive(Default)]
pub(super) struct Assignments {
    pub machines: Vec<Uuid>,
    pub blobs: Vec<Uuid>,
    pub lens: Vec<i64>,
}

pub(super) async fn assign(db: &Db, new: &Assignments) -> Result<u64, RunError<DbError>> {
    db.run_system("storage_copy_assign", async |tx| {
        let done = sqlx::query(ASSIGN)
            .bind(new.machines.as_slice())
            .bind(new.blobs.as_slice())
            .bind(new.lens.as_slice())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(done.rows_affected())
    })
    .await
}

/// Marks the files of one page of copies gone or back; returns where the next page starts, `None` at the end.
pub(super) async fn mark_gone(
    db: &Db,
    after: Option<(Uuid, Uuid)>,
    limit: i64,
    now: Timestamp,
) -> Result<Option<(Uuid, Uuid)>, RunError<DbError>> {
    db.run_system("storage_copy_mark_gone", async |tx| {
        let page: Vec<(Uuid, Uuid)> = sqlx::query_as(COPIES_PAGE)
            .bind(after.map(|(machine, _)| machine))
            .bind(after.map(|(_, blob)| blob))
            .bind(limit)
            .fetch_all(tx.conn())
            .await?;
        let (machines, blobs): (Vec<Uuid>, Vec<Uuid>) = page.iter().copied().unzip();
        sqlx::query(MARK_BACK)
            .bind(machines.as_slice())
            .bind(blobs.as_slice())
            .execute(tx.conn())
            .await?;
        sqlx::query(MARK_GONE)
            .bind(machines.as_slice())
            .bind(blobs.as_slice())
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await?;
        let full = i64::try_from(page.len()).is_ok_and(|len| len >= limit);
        Ok::<_, DbError>(if full { page.last().copied() } else { None })
    })
    .await
}

/// Stops erasing after a mass deletion, else orders the copies erased whose files went before `gone_before`.
pub(super) async fn stop_or_erase(
    db: &Db,
    now: Timestamp,
    (counted_since, stop_at): (Timestamp, i64),
    gone_before: Timestamp,
) -> Result<bool, RunError<DbError>> {
    db.run_system("storage_copy_erase_due", async |tx| {
        let stopped = sqlx::query(STOP)
            .bind(now.as_unix_micros())
            .bind(counted_since.as_unix_micros())
            .bind(stop_at)
            .execute(tx.conn())
            .await?
            .rows_affected()
            == 1;
        sqlx::query(ERASE_DUE)
            .bind(now.as_unix_micros())
            .bind(gone_before.as_unix_micros())
            .execute(tx.conn())
            .await?;
        Ok::<_, DbError>(stopped)
    })
    .await
}

pub(crate) async fn erase_account(
    db: &Db,
    account: Uuid,
    now: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_erase_account", async |tx| {
        sqlx::query(ERASE_ACCOUNT)
            .bind(account)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn stopped_at(db: &Db) -> Result<Option<Timestamp>, RunError<DbError>> {
    db.run_system("storage_erase_stop", async |tx| {
        let micros: Option<i64> = sqlx::query_scalar(STOPPED_AT)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(micros.map(Timestamp::from_unix_micros))
    })
    .await
}

pub(super) async fn release(
    db: &Db,
    audit: &sc_audit::AuditWriter,
    event: sc_audit::AuditEvent,
) -> Result<(), RunError<sc_audit::AuditError>> {
    db.run_system("storage_erase_release", async |tx| {
        for statement in [RELEASE_COPIES, RELEASE_STOP] {
            sqlx::query(statement)
                .execute(tx.conn())
                .await
                .map_err(DbError::from)?;
        }
        audit.record_in(tx, event).await
    })
    .await
}

pub(super) struct Answered {
    pub question_id: Uuid,
    pub machine_id: Uuid,
    pub key: Vec<u8>,
    pub answer: Vec<u8>,
    pub blob: BlobRef,
}

#[derive(FromRow)]
struct AnsweredRow {
    id: Uuid,
    machine_id: Uuid,
    blob_id: Uuid,
    question_key: Vec<u8>,
    answer: Vec<u8>,
    size: i64,
    wrapped_key: Vec<u8>,
    master_key_id: i16,
}

pub(super) async fn answered(db: &Db, limit: i64) -> Result<Vec<Answered>, RunError<DbError>> {
    db.run_system("storage_copy_answered", async |tx| {
        sqlx::query(DROP_UNCHECKABLE).execute(tx.conn()).await?;
        let rows: Vec<AnsweredRow> = sqlx::query_as(ANSWERED)
            .bind(limit)
            .fetch_all(tx.conn())
            .await?;
        Ok::<_, DbError>(rows.into_iter().map(Answered::from).collect())
    })
    .await
}

impl From<AnsweredRow> for Answered {
    fn from(row: AnsweredRow) -> Self {
        Answered {
            question_id: row.id,
            machine_id: row.machine_id,
            key: row.question_key,
            answer: row.answer,
            blob: BlobRef {
                blob_id: row.blob_id,
                size: row.size,
                wrapped_key: row.wrapped_key,
                master_key_id: row.master_key_id,
            },
        }
    }
}

/// `matches`: `Some` proves or disproves the copy; `None` is no verdict, and the copy is asked about again.
pub(super) async fn close(
    db: &Db,
    question_id: Uuid,
    matches: Option<bool>,
    now: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_verdict", async |tx| {
        match matches {
            Some(true) => {
                sqlx::query(PROVE)
                    .bind(question_id)
                    .bind(now.as_unix_micros())
                    .execute(tx.conn())
                    .await?;
            }
            Some(false) => {
                sqlx::query(DISPROVE)
                    .bind(question_id)
                    .execute(tx.conn())
                    .await?;
            }
            None => {}
        }
        sqlx::query(CLOSE_QUESTION)
            .bind(question_id)
            .execute(tx.conn())
            .await?;
        Ok::<_, DbError>(())
    })
    .await
}
