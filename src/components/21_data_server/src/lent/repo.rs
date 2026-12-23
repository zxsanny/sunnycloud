//! The statements behind a lent computer's requests. Every table admits system scope only, so each call is one short
//! transaction in system scope, and each statement names the computer. Times are bound as microseconds since the Unix
//! epoch (SQL never reads the clock).

use contracts::{LentFile, LentSpace};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, DbTx, RunError};
use sqlx::FromRow;
use uuid::Uuid;

/// `at!("$2")`: a bound time.
macro_rules! at {
    ($param:literal) => {
        concat!(
            "('epoch'::timestamptz + ",
            $param,
            "::bigint * interval '1 microsecond')"
        )
    };
}
pub(super) use at;

/// Computers that may be handed something: joined, their owner active.
macro_rules! in_force {
    ($machine:literal) => {
        concat!(
            "EXISTS (SELECT 1 FROM storage_machines m JOIN accounts o ON o.id = m.account_id AND o.state = 'active' ",
            "WHERE m.id = ",
            $machine,
            " AND m.state = 'joined')"
        )
    };
}

/// The main server has this file and may hand it out: committed, not moved out, not found damaged, its account not being deleted.
macro_rules! available {
    ($blob:literal) => {
        concat!(
            "EXISTS (SELECT 1 FROM blobs b JOIN accounts a ON a.id = b.account_id AND a.state <> 'deleting' WHERE b.id = ",
            $blob,
            " AND b.state = 'committed' AND b.unavailable_at IS NULL AND b.moved_out_at IS NULL)"
        )
    };
}

/// The main server cannot give this file any more: it moved out, or it was found damaged or absent. Its copies are what is
/// left of it.
macro_rules! only_copies {
    ($blobs:literal) => {
        concat!(
            "(",
            $blobs,
            ".moved_out_at IS NOT NULL OR ",
            $blobs,
            ".unavailable_at IS NOT NULL)"
        )
    };
}
pub(super) use only_copies;

/// Nobody is proving copy `c` just now: the file is not about to leave, and no computer of the same owner has an open question
/// about it. Otherwise one of them could fetch the file and answer for another that does not keep it.
macro_rules! nobody_proves {
    () => {
        "NOT EXISTS (SELECT 1 FROM storage_moves v WHERE v.blob_id = c.blob_id) \
         AND NOT EXISTS (SELECT 1 FROM storage_questions q JOIN storage_machines qm ON qm.id = q.machine_id \
         JOIN storage_machines cm ON cm.account_id = qm.account_id WHERE cm.id = c.machine_id AND q.blob_id = c.blob_id)"
    };
}

const REPORT_SPACE: &str = "UPDATE storage_machines SET limit_bytes = $2, used_bytes = $3, free_bytes = $4 \
     WHERE id = $1 AND state = 'joined'";

/// Copies of an account being deleted go at the next contact, whatever else waits (D69).
const ERASE_DELETING: &str = concat!(
    "UPDATE storage_copies SET erase_ordered_at = ",
    at!("$2"),
    " WHERE machine_id = $1 AND erase_ordered_at IS NULL \
     AND account_id IN (SELECT id FROM accounts WHERE state = 'deleting')"
);

/// A copy that was never handed out is nowhere: no order is needed.
const FORGET_UNSENT: &str = "DELETE FROM storage_copies WHERE machine_id = $1 AND erase_ordered_at IS NOT NULL \
     AND handed_out_at IS NULL AND claimed_at IS NULL";

const TO_ERASE: &str = "SELECT blob_id FROM storage_copies WHERE machine_id = $1 AND erase_ordered_at IS NOT NULL \
     ORDER BY blob_id LIMIT $2";

const TO_FETCH: &str = concat!(
    "SELECT c.blob_id, c.stored_len FROM storage_copies c WHERE c.machine_id = $1 AND c.claimed_at IS NULL \
     AND c.erase_ordered_at IS NULL AND c.gone_at IS NULL AND ",
    available!("c.blob_id"),
    " AND ",
    nobody_proves!(),
    " ORDER BY c.handed_out_at NULLS LAST, c.blob_id LIMIT $2"
);

/// Files the main server found damaged or missing, and moved files it wants back, with a copy here. The smallest
/// come first: one that does not fit on the main disk yet never holds up one that does. A copy nobody could check (an older database was restored) is asked for too: every byte is checked when it arrives.
const TO_OFFER: &str = "SELECT c.blob_id, c.stored_len FROM blobs b JOIN storage_copies c ON c.blob_id = b.id \
     WHERE c.machine_id = $1 AND c.claimed_at IS NOT NULL AND c.erase_ordered_at IS NULL \
     AND ((b.state = 'committed' AND b.unavailable_at IS NOT NULL) \
     OR EXISTS (SELECT 1 FROM storage_returns r WHERE r.blob_id = b.id)) \
     ORDER BY c.stored_len, c.blob_id LIMIT $2";

/// A question that ran out unanswered ends the earlier proof: whether the copy is still there is not known. It stays on
/// record as held, and is asked about again.
const UNPROVE_EXPIRED: &str = concat!(
    "UPDATE storage_copies c SET proven_at = NULL FROM storage_questions q WHERE q.machine_id = $1 \
     AND q.answer IS NULL AND q.expires_at <= ",
    at!("$2"),
    " AND c.machine_id = q.machine_id AND c.blob_id = q.blob_id"
);

const DROP_EXPIRED: &str = concat!(
    "DELETE FROM storage_questions WHERE machine_id = $1 AND answer IS NULL AND expires_at <= ",
    at!("$2")
);

/// Copies to ask about: those of a file about to leave the main disk that were not asked for this move, then never proven
/// ones, then the ones proven longest ago, before `$2`.
const TO_ASK: &str = concat!(
    "SELECT c.blob_id, c.stored_len FROM storage_copies c LEFT JOIN storage_moves v ON v.blob_id = c.blob_id \
     AND c.proven_for IS DISTINCT FROM v.id WHERE c.machine_id = $1 AND c.claimed_at IS NOT NULL \
     AND c.erase_ordered_at IS NULL AND c.gone_at IS NULL AND (v.id IS NOT NULL OR c.proven_at IS NULL OR c.proven_at <= ",
    at!("$2"),
    ") AND NOT EXISTS (SELECT 1 FROM storage_questions q WHERE q.machine_id = c.machine_id AND q.blob_id = c.blob_id) \
     AND ",
    available!("c.blob_id"),
    " ORDER BY v.id IS NULL, c.proven_at NULLS FIRST, c.blob_id LIMIT $3"
);

const OPEN_BYTES: &str = "SELECT count(*), LEAST(COALESCE(sum(c.stored_len), 0), 9223372036854775807)::bigint FROM storage_questions q \
     JOIN storage_copies c ON c.machine_id = q.machine_id AND c.blob_id = q.blob_id WHERE q.machine_id = $1";

/// A question asked while the file is about to leave belongs to that move: only its answer lets the file go.
const ASK: &str = concat!(
    "INSERT INTO storage_questions (id, machine_id, blob_id, question_key, asked_at, expires_at, move_id) VALUES ($1, $2, $3, $4, ",
    at!("$5"),
    ", ",
    at!("$6"),
    ", (SELECT v.id FROM storage_moves v WHERE v.blob_id = $3)) ON CONFLICT (machine_id, blob_id) DO NOTHING"
);

const OPEN_QUESTIONS: &str = "SELECT id, blob_id, question_key FROM storage_questions \
     WHERE machine_id = $1 AND answer IS NULL ORDER BY asked_at, id LIMIT $2";

/// Records the hand-out before a byte leaves. While somebody proves it nothing is handed out, or the
/// computer could answer with bytes it does not keep; after it, the earlier proof no longer holds.
const HAND_OUT: &str = concat!(
    "UPDATE storage_copies c SET handed_out_at = COALESCE(c.handed_out_at, ",
    at!("$3"),
    "), claimed_at = NULL, proven_at = NULL WHERE c.machine_id = $1 AND c.blob_id = $2 \
     AND c.erase_ordered_at IS NULL AND c.gone_at IS NULL AND ",
    in_force!("c.machine_id"),
    " AND ",
    available!("c.blob_id"),
    " AND ",
    nobody_proves!()
);

const CLAIM: &str = concat!(
    "UPDATE storage_copies SET claimed_at = ",
    at!("$3"),
    " WHERE machine_id = $1 AND blob_id = ANY($2) AND claimed_at IS NULL"
);

/// Copies this database has no row for (the computer joined again, or an older database was restored). Known files
/// become copies like any other, never shorter than the file; unknown ones count as gone from now on, with the usual
/// 30 days.
const ADOPT: &str = concat!(
    "INSERT INTO storage_copies (machine_id, blob_id, account_id, stored_len, handed_out_at, claimed_at, gone_at) \
     SELECT $1, h.blob_id, b.account_id, GREATEST(h.stored_len, b.size), ",
    at!("$4"),
    ", ",
    at!("$4"),
    ", CASE WHEN b.id IS NULL THEN ",
    at!("$4"),
    " END FROM unnest($2::uuid[], $3::bigint[]) AS h (blob_id, stored_len) LEFT JOIN blobs b ON b.id = h.blob_id \
     ON CONFLICT (machine_id, blob_id) DO NOTHING"
);

const LOSE: &str = "UPDATE storage_copies SET claimed_at = NULL, proven_at = NULL \
     WHERE machine_id = $1 AND blob_id = ANY($2)";

const DROP_QUESTIONS: &str =
    "DELETE FROM storage_questions WHERE machine_id = $1 AND blob_id = ANY($2)";

const ANSWER: &str = concat!(
    "UPDATE storage_questions q SET answer = g.answer FROM unnest($2::uuid[], $3::bytea[]) AS g (id, answer) \
     WHERE q.id = g.id AND q.machine_id = $1 AND q.answer IS NULL AND q.expires_at > ",
    at!("$4")
);

const ERASED: &str = "DELETE FROM storage_copies WHERE machine_id = $1 AND blob_id = ANY($2) \
     AND erase_ordered_at IS NOT NULL";

const FORGET_COPIES: &str = "DELETE FROM storage_copies c USING storage_machines m \
     WHERE c.machine_id = $1 AND m.id = c.machine_id AND m.state = 'removed'";

const FORGET_MACHINE: &str = "DELETE FROM storage_machines WHERE id = $1 AND state = 'removed'";

/// How much one contact returns.
pub(super) struct Page {
    pub files: i64,
    pub offers: i64,
    pub questions: i64,
    /// Stored bytes of all open questions of one computer; at least one question is always open.
    pub question_bytes: i64,
    /// Copies proven at or before this are asked about again.
    pub ask_again_before: Timestamp,
    pub question_expires_at: Timestamp,
}

#[derive(FromRow)]
pub(super) struct FileRow {
    pub blob_id: Uuid,
    pub stored_len: i64,
}

#[derive(FromRow)]
pub(super) struct QuestionRow {
    pub id: Uuid,
    pub blob_id: Uuid,
    pub question_key: Vec<u8>,
}

pub(super) struct WorkRows {
    pub erase: Vec<Uuid>,
    pub fetch: Vec<FileRow>,
    pub offer: Vec<FileRow>,
    pub questions: Vec<QuestionRow>,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum WorkError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("no random bytes for a question")]
    Random(#[from] getrandom::Error),
}

/// `new_question` makes an id and a key; it is called once per question.
pub(super) async fn work(
    db: &Db,
    machine_id: Uuid,
    space: &[i64; 3],
    now: Timestamp,
    page: &Page,
    new_question: impl Fn() -> Result<(Uuid, [u8; 32]), getrandom::Error> + Send + Sync,
) -> Result<WorkRows, RunError<WorkError>> {
    db.run_system("storage_machine_work", async |tx| {
        sqlx::query(REPORT_SPACE)
            .bind(machine_id)
            .bind(space[0])
            .bind(space[1])
            .bind(space[2])
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        for order in [ERASE_DELETING, UNPROVE_EXPIRED, DROP_EXPIRED] {
            sqlx::query(order)
                .bind(machine_id)
                .bind(now.as_unix_micros())
                .execute(tx.conn())
                .await
                .map_err(DbError::from)?;
        }
        sqlx::query(FORGET_UNSENT)
            .bind(machine_id)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        ask(tx, machine_id, now, page, new_question).await?;
        let erase = sqlx::query_scalar(TO_ERASE)
            .bind(machine_id)
            .bind(page.files)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)?;
        let fetch = files(tx, TO_FETCH, machine_id, page.files).await?;
        let offer = files(tx, TO_OFFER, machine_id, page.offers).await?;
        let questions = sqlx::query_as(OPEN_QUESTIONS)
            .bind(machine_id)
            .bind(page.questions)
            .fetch_all(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok(WorkRows {
            erase,
            fetch,
            offer,
            questions,
        })
    })
    .await
}

async fn files(
    tx: &mut DbTx,
    statement: &'static str,
    machine_id: Uuid,
    limit: i64,
) -> Result<Vec<FileRow>, DbError> {
    sqlx::query_as(statement)
        .bind(machine_id)
        .bind(limit)
        .fetch_all(tx.conn())
        .await
        .map_err(DbError::from)
}

/// Opens new questions up to the page's count and bytes, so the main server never owes more reading than it can do.
async fn ask(
    tx: &mut DbTx,
    machine_id: Uuid,
    now: Timestamp,
    page: &Page,
    new_question: impl Fn() -> Result<(Uuid, [u8; 32]), getrandom::Error>,
) -> Result<(), WorkError> {
    let (mut open, mut bytes): (i64, i64) = sqlx::query_as(OPEN_BYTES)
        .bind(machine_id)
        .fetch_one(tx.conn())
        .await
        .map_err(DbError::from)?;
    if open >= page.questions || bytes >= page.question_bytes {
        return Ok(());
    }
    let candidates: Vec<FileRow> = sqlx::query_as(TO_ASK)
        .bind(machine_id)
        .bind(page.ask_again_before.as_unix_micros())
        .bind(page.questions - open)
        .fetch_all(tx.conn())
        .await
        .map_err(DbError::from)?;
    for file in candidates {
        bytes = bytes.saturating_add(file.stored_len);
        if open > 0 && bytes > page.question_bytes {
            break;
        }
        open += 1;
        let (id, key) = new_question()?;
        sqlx::query(ASK)
            .bind(id)
            .bind(machine_id)
            .bind(file.blob_id)
            .bind(key.as_slice())
            .bind(now.as_unix_micros())
            .bind(page.question_expires_at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
    }
    Ok(())
}

/// True when the file may be handed to this computer; its hand-out is then on record.
pub(super) async fn hand_out(
    db: &Db,
    machine_id: Uuid,
    blob_id: Uuid,
    now: Timestamp,
) -> Result<bool, RunError<DbError>> {
    db.run_system("storage_copy_hand_out", async |tx| {
        let done = sqlx::query(HAND_OUT)
            .bind(machine_id)
            .bind(blob_id)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        Ok::<_, DbError>(done.rows_affected() == 1)
    })
    .await
}

/// `lens` are the stored lengths of `files`, in order.
pub(super) async fn held(
    db: &Db,
    machine_id: Uuid,
    files: &[LentFile],
    lens: &[i64],
    now: Timestamp,
) -> Result<(), RunError<DbError>> {
    let ids: Vec<Uuid> = files.iter().map(|file| file.blob_id).collect();
    db.run_system("storage_copy_held", async |tx| {
        sqlx::query(CLAIM)
            .bind(machine_id)
            .bind(ids.as_slice())
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await?;
        sqlx::query(ADOPT)
            .bind(machine_id)
            .bind(ids.as_slice())
            .bind(lens)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await?;
        Ok::<_, DbError>(())
    })
    .await
}

pub(crate) async fn lost(
    db: &Db,
    machine_id: Uuid,
    blob_ids: &[Uuid],
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_lost", async |tx| {
        for statement in [DROP_QUESTIONS, LOSE] {
            sqlx::query(statement)
                .bind(machine_id)
                .bind(blob_ids)
                .execute(tx.conn())
                .await?;
        }
        Ok::<_, DbError>(())
    })
    .await
}

pub(super) async fn answer(
    db: &Db,
    machine_id: Uuid,
    ids: &[Uuid],
    digests: &[Vec<u8>],
    now: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_answer", async |tx| {
        sqlx::query(ANSWER)
            .bind(machine_id)
            .bind(ids)
            .bind(digests)
            .bind(now.as_unix_micros())
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn erased(
    db: &Db,
    machine_id: Uuid,
    blob_ids: &[Uuid],
) -> Result<(), RunError<DbError>> {
    db.run_system("storage_copy_erased", async |tx| {
        sqlx::query(ERASED)
            .bind(machine_id)
            .bind(blob_ids)
            .execute(tx.conn())
            .await
            .map(|_| ())
            .map_err(DbError::from)
    })
    .await
}

pub(super) async fn forget_removed(db: &Db, machine_id: Uuid) -> Result<(), RunError<DbError>> {
    db.run_system("storage_machine_forget", async |tx| {
        for statement in [FORGET_COPIES, FORGET_MACHINE] {
            sqlx::query(statement)
                .bind(machine_id)
                .execute(tx.conn())
                .await?;
        }
        Ok::<_, DbError>(())
    })
    .await
}

/// The three figures as the database keeps them; `None` for one no disk has.
pub(super) fn space_columns(space: LentSpace) -> Option<[i64; 3]> {
    Some([
        i64::try_from(space.limit).ok()?,
        i64::try_from(space.used).ok()?,
        i64::try_from(space.free).ok()?,
    ])
}
