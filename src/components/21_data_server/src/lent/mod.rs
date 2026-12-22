//! Copies on lent computers, on the main server (AZ-4740, AZ-4741, decisions D66, D68, D69). [`MainLentCopies`] answers a
//! computer: what to fetch, what to prove, what to erase. [`LentCopyJanitor`] is the main server's own step: it assigns
//! new copies, notices files that are gone, orders copies erased and checks the answers.
//!
//! A file may exist only as copies (`blobs.moved_out_at`, AZ-4747). Such a copy is never erased for a limit or a removal
//! before the file is safe without it; with fewer than two good copies the file is wanted back.
//!
//! Three rules hold everywhere here. A copy is on record before its first byte leaves, and stays on record until the
//! computer says it is erased. A copy counts only while it is proven: the computer answered a random question about the
//! whole file as the main server answers it from its own checked file. Silence, a refusal or a missing row is never a
//! reason to erase or to call a copy damaged.

mod good_repo;
mod janitor;
mod move_repo;
mod mover;
mod plan;
pub(crate) mod pool;
pub(crate) mod pool_repo;
pub(crate) mod repo;
pub(crate) mod step_repo;

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    Actor, BlobError, ByteRange, ByteStream, CopyAnswer, CopyQuestion, EpochAdmin, EraseStopError,
    LentCopies, LentCopyError, LentEraseStop, LentFile, LentSpace, LentWork, MAX_LENT_RANGE,
    MAX_LENT_REPORT, MovedFiles, StorageMachineIdentity, StoredBlobs, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter};
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_ids::new_id;
use uuid::Uuid;

use crate::{admin, fault};

use good_repo::Good;
pub use janitor::LentCopyJanitor;
pub use pool::LentSharedSpace;
pub(crate) use repo::lost as copies_lost;

/// How long a computer has to answer: reading 100 GB from a slow disk takes the better part of an hour.
const ANSWER_WITHIN: Duration = Duration::from_secs(24 * 3600);

/// A proven copy is asked about again after this time.
const PROOF_LASTS: Duration = Duration::from_secs(30 * 24 * 3600);

const FILES_PER_CONTACT: i64 = 500;
const OFFERS_PER_CONTACT: i64 = 10;
const FILES_PER_LOOK: i64 = 1000;

/// Open questions of one computer, by count and by stored bytes: the main server reads each of these files once.
const OPEN_QUESTIONS: i64 = 500;
const OPEN_QUESTION_BYTES: i64 = 20 * 1024 * 1024 * 1024;

pub struct MainLentCopies {
    db: Db,
    clock: Arc<dyn Clock>,
    epoch: Arc<dyn EpochAdmin>,
    stored: Arc<dyn StoredBlobs>,
    moved: Arc<dyn MovedFiles>,
    audit: AuditWriter,
}

impl MainLentCopies {
    /// `stored` and `moved` are the main server's own volume.
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        epoch: Arc<dyn EpochAdmin>,
        (stored, moved): (Arc<dyn StoredBlobs>, Arc<dyn MovedFiles>),
        audit: AuditWriter,
    ) -> Self {
        MainLentCopies {
            db,
            clock,
            epoch,
            stored,
            moved,
            audit,
        }
    }

    /// What a removed computer gets: the order to erase everything, or first the files that are not safe without it.
    async fn farewell(&self, machine_id: Uuid) -> Result<LentWork, LentCopyError> {
        let status = self
            .epoch
            .marker_status()
            .await
            .map_err(|error| failed("database epoch not read", error))?;
        let now = self.clock.now_utc();
        let good = Good::at(now, status.db_epoch).ok_or_else(|| {
            LentCopyError::Unexpected(fault::event("lent copy times out of range", None))
        })?;
        let needed = async || {
            good_repo::needed(&self.db, machine_id, good, OFFERS_PER_CONTACT)
                .await
                .map_err(|error| failed("files of a removed computer not read", error))
        };
        let mut needed_now = needed().await?;
        if needed_now.is_empty() && self.misses_files_of(machine_id, now).await? {
            needed_now = needed().await?;
        }
        if needed_now.is_empty() {
            return Ok(LentWork::EraseEverything);
        }
        Ok(LentWork::Some {
            erase: Vec::new(),
            fetch: Vec::new(),
            questions: Vec::new(),
            offer: needed_now.into_iter().filter_map(lent_file).collect(),
        })
    }

    /// Looks for every file of a computer that is about to erase everything, before it does: a file that is absent although
    /// the database says it is here (an older database was restored) is marked, and so asked back. `true` when one was.
    async fn misses_files_of(
        &self,
        machine_id: Uuid,
        now: Timestamp,
    ) -> Result<bool, LentCopyError> {
        let mut after = None;
        let mut absent = 0;
        loop {
            let page = good_repo::believed(&self.db, machine_id, after, FILES_PER_LOOK)
                .await
                .map_err(|error| failed("files of a removed computer not read", error))?;
            absent += self
                .moved
                .mark_absent(&page, now)
                .await
                .map_err(|error| failed("absent files not marked", error))?;
            let full = i64::try_from(page.len()).is_ok_and(|len| len >= FILES_PER_LOOK);
            after = page.last().copied().filter(|_| full);
            if after.is_none() {
                return Ok(absent > 0);
            }
        }
    }

    fn page(&self, now: Timestamp) -> Result<repo::Page, LentCopyError> {
        let out_of_range =
            || LentCopyError::Unexpected(fault::event("lent copy times out of range", None));
        Ok(repo::Page {
            files: FILES_PER_CONTACT,
            offers: OFFERS_PER_CONTACT,
            questions: OPEN_QUESTIONS,
            question_bytes: OPEN_QUESTION_BYTES,
            ask_again_before: now.checked_sub(PROOF_LASTS).ok_or_else(out_of_range)?,
            question_expires_at: now.checked_add(ANSWER_WITHIN).ok_or_else(out_of_range)?,
        })
    }
}

/// An id and a key nobody can guess; a key is used for one question only.
fn new_question(clock: &dyn Clock) -> Result<(Uuid, [u8; 32]), getrandom::Error> {
    let mut key = [0; 32];
    getrandom::fill(&mut key)?;
    Ok((new_id(clock), key))
}

fn check_report(entries: usize) -> Result<(), LentCopyError> {
    if entries > MAX_LENT_REPORT {
        return Err(LentCopyError::Invalid);
    }
    Ok(())
}

#[async_trait]
impl LentCopies for MainLentCopies {
    async fn work(
        &self,
        machine: StorageMachineIdentity,
        space: LentSpace,
    ) -> Result<LentWork, LentCopyError> {
        if machine.removed {
            return self.farewell(machine.id).await;
        }
        let space = repo::space_columns(space).ok_or(LentCopyError::Invalid)?;
        let now = self.clock.now_utc();
        let page = self.page(now)?;
        let rows = repo::work(&self.db, machine.id, &space, now, &page, || {
            new_question(self.clock.as_ref())
        })
        .await
        .map_err(|error| failed("work of a lent computer not read", error))?;
        let mut questions = Vec::with_capacity(rows.questions.len());
        for row in rows.questions {
            let key = <[u8; 32]>::try_from(row.question_key).map_err(|_| {
                LentCopyError::Unexpected(fault::event("stored question has no key", None))
            })?;
            questions.push(CopyQuestion {
                id: row.id,
                blob_id: row.blob_id,
                key,
            });
        }
        Ok(LentWork::Some {
            erase: rows.erase,
            fetch: rows.fetch.into_iter().filter_map(lent_file).collect(),
            questions,
            offer: rows.offer.into_iter().filter_map(lent_file).collect(),
        })
    }

    async fn open(
        &self,
        machine_id: Uuid,
        blob_id: Uuid,
        range: ByteRange,
    ) -> Result<ByteStream, LentCopyError> {
        if range.end < range.start || range.end - range.start >= MAX_LENT_RANGE {
            return Err(LentCopyError::RangeNotSatisfiable);
        }
        let allowed = repo::hand_out(&self.db, machine_id, blob_id, self.clock.now_utc())
            .await
            .map_err(|error| failed("hand-out not recorded", error))?;
        if !allowed {
            return Err(LentCopyError::NotAvailable);
        }
        self.stored
            .open_stored(blob_id, Some(range))
            .await
            .map_err(|error| match error {
                BlobError::BlobMissing => LentCopyError::NotAvailable,
                BlobError::RangeNotSatisfiable => LentCopyError::RangeNotSatisfiable,
                other => failed("stored file not opened", other),
            })
    }

    async fn held(&self, machine_id: Uuid, files: &[LentFile]) -> Result<(), LentCopyError> {
        check_report(files.len())?;
        let lens = files
            .iter()
            .map(|file| i64::try_from(file.stored_len))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| LentCopyError::Invalid)?;
        repo::held(&self.db, machine_id, files, &lens, self.clock.now_utc())
            .await
            .map_err(|error| failed("held copies not recorded", error))
    }

    async fn lost(&self, machine_id: Uuid, blob_ids: &[Uuid]) -> Result<(), LentCopyError> {
        check_report(blob_ids.len())?;
        repo::lost(&self.db, machine_id, blob_ids)
            .await
            .map_err(|error| failed("lost copies not recorded", error))
    }

    async fn answer(&self, machine_id: Uuid, answers: &[CopyAnswer]) -> Result<(), LentCopyError> {
        check_report(answers.len())?;
        let ids: Vec<Uuid> = answers.iter().map(|answer| answer.question_id).collect();
        let digests: Vec<Vec<u8>> = answers
            .iter()
            .map(|answer| answer.digest.to_vec())
            .collect();
        repo::answer(&self.db, machine_id, &ids, &digests, self.clock.now_utc())
            .await
            .map_err(|error| failed("answers not kept", error))
    }

    async fn erased(&self, machine_id: Uuid, blob_ids: &[Uuid]) -> Result<(), LentCopyError> {
        check_report(blob_ids.len())?;
        repo::erased(&self.db, machine_id, blob_ids)
            .await
            .map_err(|error| failed("erased copies not struck off", error))
    }

    async fn erased_everything(
        &self,
        machine: StorageMachineIdentity,
    ) -> Result<(), LentCopyError> {
        if !machine.removed {
            return Err(LentCopyError::NotAvailable);
        }
        repo::forget_removed(&self.db, machine.id)
            .await
            .map_err(|error| failed("removed computer not struck off", error))
    }
}

#[async_trait]
impl LentEraseStop for MainLentCopies {
    async fn stopped_at(&self, actor: &Actor) -> Result<Option<Timestamp>, EraseStopError> {
        if !admin::may_administer(actor) {
            return Err(EraseStopError::Forbidden);
        }
        step_repo::stopped_at(&self.db).await.map_err(|error| {
            EraseStopError::Unexpected(fault::caused("erase stop not read", None, error))
        })
    }

    async fn release(&self, actor: &Actor) -> Result<(), EraseStopError> {
        if !admin::may_administer(actor) {
            return Err(EraseStopError::Forbidden);
        }
        let (account, session) = admin::audit_actor(actor);
        let event = AuditEvent {
            actor_account_id: account,
            actor_session_id: session,
            detail: AuditDetail::new().with_code("action", "lent_copy_erasing_released"),
            ..AuditEvent::new(AuditEventKind::AdminAction)
        };
        step_repo::release(&self.db, &self.audit, event)
            .await
            .map_err(|error| {
                EraseStopError::Unexpected(fault::caused("erase stop not released", None, error))
            })
    }
}

/// The table's check keeps lengths at 0 or more.
fn lent_file(row: repo::FileRow) -> Option<LentFile> {
    Some(LentFile {
        blob_id: row.blob_id,
        stored_len: u64::try_from(row.stored_len).ok()?,
    })
}

fn failed<E>(what: &'static str, error: E) -> LentCopyError
where
    E: std::error::Error + Send + Sync + 'static,
{
    LentCopyError::Unexpected(fault::caused(what, None, error))
}
