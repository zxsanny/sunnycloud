//! The main server's own step over lent copies, run once a minute. Every part is bounded, and the places it stopped at
//! are kept in memory: after a restart it starts again from the first file, which only costs time.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    BlobError, CycleStats, EpochAdmin, Janitor, JanitorError, MovedFiles, StoredAnswer,
    StoredAnswers, async_trait,
};
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_ids::ct_eq;
use sc_observability::{log_error, log_warn};
use tokio::sync::Mutex;
use uuid::Uuid;

use super::good_repo::{self, Good};
use super::mover::Mover;
use super::plan::{Lender, choose};
use super::pool_repo;
use super::step_repo::{self, Answered, Assignments};
use crate::fault;

/// How long a copy outlives its file (D69).
const ERASE_AFTER: Duration = Duration::from_secs(30 * 24 * 3600);

/// This many users' files gone within [`MASS_WITHIN`] stop erasing (D12's figures).
const MASS_FILES: i64 = 200;
const MASS_WITHIN: Duration = Duration::from_secs(24 * 3600);

const PAGE: i64 = 1000;
/// Pages of files, and of copies, one step looks at.
const PAGES: usize = 20;

/// One step stops taking up new answers after this time; a file already being read is finished.
const CHECKING_TIME: Duration = Duration::from_secs(40);
const ANSWERS: i64 = 500;

#[derive(Default)]
struct Cursors {
    files: Option<Uuid>,
    copies: Option<(Uuid, Uuid)>,
}

pub struct LentCopyJanitor {
    db: Db,
    clock: Arc<dyn Clock>,
    epoch: Arc<dyn EpochAdmin>,
    answers: Arc<dyn StoredAnswers>,
    moved: Arc<dyn MovedFiles>,
    mover: Mover,
    cursors: Mutex<Cursors>,
}

impl LentCopyJanitor {
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        epoch: Arc<dyn EpochAdmin>,
        answers: Arc<dyn StoredAnswers>,
        moved: Arc<dyn MovedFiles>,
    ) -> Self {
        LentCopyJanitor {
            mover: Mover::new(db.clone(), Arc::clone(&clock), Arc::clone(&moved)),
            moved,
            db,
            clock,
            epoch,
            answers,
            cursors: Mutex::default(),
        }
    }

    async fn good(&self, now: Timestamp) -> Result<Good, JanitorError> {
        let status = self
            .epoch
            .marker_status()
            .await
            .map_err(|error| failed("database epoch not read", error))?;
        Good::at(now, status.db_epoch).ok_or_else(good_repo::out_of_range)
    }

    /// Wants moved files back that fewer than two people hold safely.
    async fn want_back(&self, now: Timestamp, good: Good) -> Result<(), JanitorError> {
        let new = good_repo::want_back(&self.db, good, now)
            .await
            .map_err(|error| failed("moved files not wanted back", error))?;
        if new > 0 {
            log_warn!(
                "files come back from lent computers: fewer than two people hold them safely",
                err_code = "moved_files_wanted_back"
            );
        }
        Ok(())
    }

    /// Gives files a copy on two computers of two people. Returns the copies assigned.
    async fn assign(
        &self,
        now: Timestamp,
        good: Good,
        cursor: &mut Option<Uuid>,
    ) -> Result<u64, JanitorError> {
        let over = step_repo::over_limit(&self.db)
            .await
            .map_err(|error| failed("copies over a limit not read", error))?;
        // A copy may be all that is left of a file nobody missed yet; marked, it is kept.
        self.moved
            .mark_absent(&over, now)
            .await
            .map_err(|error| failed("absent files not marked", error))?;
        let mut lenders: HashMap<Uuid, Lender> =
            step_repo::lenders(&self.db, good.epoch, good.heard_after, now)
                .await
                .map_err(|error| failed("lent computers not read", error))?
                .into_iter()
                .map(|row| (row.id, lender(&row)))
                .collect();
        let mut assigned = 0;
        for _ in 0..PAGES {
            if lenders.values().all(|lender| lender.room == 0) {
                break;
            }
            let page = step_repo::page(&self.db, *cursor, PAGE)
                .await
                .map_err(|error| failed("files without copies not read", error))?;
            let mut new = Assignments::default();
            for file in page.iter().filter(|file| file.wanted) {
                let len = self
                    .answers
                    .stored_len_of(file.size)
                    .map_err(|error| failed("stored length not known", error))?;
                let stored_len = i64::try_from(len)
                    .map_err(|error| failed("stored length out of range", error))?;
                for machine in choose(&mut lenders, &file.present, &file.kept, len) {
                    new.machines.push(machine);
                    new.blobs.push(file.id);
                    new.lens.push(stored_len);
                }
            }
            if !new.machines.is_empty() {
                assigned += step_repo::assign(&self.db, &new)
                    .await
                    .map_err(|error| failed("copies not assigned", error))?;
            }
            let full = i64::try_from(page.len()).is_ok_and(|len| len >= PAGE);
            *cursor = if full {
                page.last().map(|file| file.id)
            } else {
                None
            };
            if !full {
                break;
            }
        }
        Ok(assigned)
    }

    async fn retire(
        &self,
        now: Timestamp,
        cursor: &mut Option<(Uuid, Uuid)>,
    ) -> Result<(), JanitorError> {
        for _ in 0..PAGES {
            *cursor = step_repo::mark_gone(&self.db, *cursor, PAGE, now)
                .await
                .map_err(|error| failed("copies of gone files not marked", error))?;
            if cursor.is_none() {
                break;
            }
        }
        let counted_since = before(now, MASS_WITHIN)?;
        let gone_before = before(now, ERASE_AFTER)?;
        let stopped =
            step_repo::stop_or_erase(&self.db, now, (counted_since, MASS_FILES), gone_before)
                .await
                .map_err(|error| failed("copies of gone files not ordered erased", error))?;
        if stopped {
            log_error!(
                "erasing of lent copies stopped: many files were deleted within a day; an administrator decides"
            );
        }
        Ok(())
    }

    /// Works out the answers and compares. Returns the questions closed.
    async fn check_answers(&self) -> Result<u64, JanitorError> {
        let started = self.clock.monotonic();
        let answered = step_repo::answered(&self.db, ANSWERS)
            .await
            .map_err(|error| failed("answers not read", error))?;
        let mut closed = 0;
        for item in answered {
            if self.clock.monotonic().saturating_duration_since(started) >= CHECKING_TIME {
                break;
            }
            let matches = self.verdict(&item).await?;
            step_repo::close(&self.db, item.question_id, matches, self.clock.now_utc())
                .await
                .map_err(|error| failed("verdict not stored", error))?;
            closed += 1;
        }
        Ok(closed)
    }

    /// `None`: this server cannot tell, which says nothing about the copy.
    async fn verdict(&self, item: &Answered) -> Result<Option<bool>, JanitorError> {
        let key = <[u8; 32]>::try_from(item.key.as_slice())
            .map_err(|error| failed("stored question has no key", error))?;
        match self.answers.answer(&item.blob, &key).await {
            Ok(StoredAnswer::Digest(digest)) => {
                let matches = ct_eq(&digest, &item.answer);
                if !matches {
                    log_warn!(
                        "a lent copy is wrong; it is fetched again",
                        err = &*fault::blob_event(
                            "lent copy answered wrongly",
                            item.machine_id,
                            item.blob.blob_id
                        )
                    );
                }
                Ok(Some(matches))
            }
            Ok(StoredAnswer::OwnFileDamaged | StoredAnswer::KeyNotHeld)
            | Err(BlobError::BlobMissing) => Ok(None),
            Err(error) => Err(failed("own file not read for a question", error)),
        }
    }
}

/// Room is what the owner allows less what is booked, and never more than the disk still has.
fn lender(row: &step_repo::LenderRow) -> Lender {
    let room = (row.limit_bytes - row.booked).min(row.free_bytes - row.under_way);
    Lender {
        owner: row.account_id,
        room: u64::try_from(room).unwrap_or(0),
    }
}

pub(super) fn before(now: Timestamp, by: Duration) -> Result<Timestamp, JanitorError> {
    now.checked_sub(by)
        .ok_or_else(|| JanitorError::Unexpected(fault::event("time out of range", None)))
}

pub(super) fn failed<E>(what: &'static str, error: E) -> JanitorError
where
    E: std::error::Error + Send + Sync + 'static,
{
    JanitorError::Unexpected(fault::caused(what, None, error))
}

#[async_trait]
impl Janitor for LentCopyJanitor {
    fn name(&self) -> &'static str {
        "lent_copies"
    }

    async fn run_cycle(&self, now: Timestamp) -> Result<CycleStats, JanitorError> {
        let mut cursors = self.cursors.lock().await;
        self.mover.settle().await?;
        let good = self.good(now).await?;
        let mut processed = self.assign(now, good, &mut cursors.files).await?;
        self.want_back(now, good).await?;
        self.mover.check_copies(now).await?;
        self.retire(now, &mut cursors.copies).await?;
        pool_repo::forget_hours(&self.db, now)
            .await
            .map_err(|error| failed("old contact hours not forgotten", error))?;
        processed += self.check_answers().await?;
        processed += self.mover.run(now, good).await?;
        Ok(CycleStats { processed })
    }
}
