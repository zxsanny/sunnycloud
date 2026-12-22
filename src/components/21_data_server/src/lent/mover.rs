//! Files leave the main disk when it runs full (AZ-4750, D66, D71): the largest old files first, each only after computers of
//! two people answered a question asked for this very move and handed out random pieces of it. Files that left are read in
//! pieces every week (AZ-4749).

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use contracts::{CopyCheck, JanitorError, MainRoom, MovedFiles};
use sc_clock::{Clock, MonotonicInstant, Timestamp};
use sc_db::Db;
use sc_ids::new_id;
use sc_observability::{log_error, log_info};
use uuid::Uuid;

use super::good_repo::Good;
use super::janitor::{before, failed};
use super::move_repo::{self, Leaving, NewMove};
use crate::fault;

/// Files start to leave below this share of free room, and as many are chosen as bring it up to [`UNTIL_PERCENT`].
const BELOW_PERCENT: u64 = 15;
const UNTIL_PERCENT: u64 = 20;

const OLDER_THAN: Duration = Duration::from_secs(30 * 24 * 3600);
const MOVE_LASTS: Duration = Duration::from_secs(24 * 3600);
/// Both computers were heard from within this time when the file leaves.
const HEARD_JUST_NOW: Duration = Duration::from_secs(10 * 60);
const CHECK_AGAIN_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);

const PAGE: i64 = 500;
/// One step starts no new check over the reading connections after this time, for each of its two parts.
const READING_TIME: Duration = Duration::from_secs(20);

/// A computer that needs longer for the pieces of one check counts as one that cannot be read.
const ONE_CHECK: Duration = Duration::from_secs(15);

pub(super) struct Mover {
    db: Db,
    clock: Arc<dyn Clock>,
    moved: Arc<dyn MovedFiles>,
    /// Files marked as moved out are really gone from the disk.
    settled: AtomicBool,
}

impl Mover {
    pub fn new(db: Db, clock: Arc<dyn Clock>, moved: Arc<dyn MovedFiles>) -> Self {
        Mover {
            db,
            clock,
            moved,
            settled: AtomicBool::new(false),
        }
    }

    /// After a start, and after a file that could not leave as planned: files that are marked but still here are not moved out.
    pub async fn settle(&self) -> Result<(), JanitorError> {
        if self.settled.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.moved
            .settle()
            .await
            .map_err(|error| failed("moved files not settled", error))?;
        self.settled.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Reads pieces of the copies of moved files whose proof is a week old. A wrong one no longer counts afterwards; a
    /// computer that cannot be read keeps its proof until the proof is too old.
    pub async fn check_copies(&self, now: Timestamp) -> Result<(), JanitorError> {
        let old = before(now, CHECK_AGAIN_AFTER)?;
        let due = move_repo::due_checks(&self.db, old, &self.moved.connected(), PAGE)
            .await
            .map_err(|error| failed("copies to check not read", error))?;
        let mut reading = Reading::new(self);
        for (machine_id, blob_id) in due {
            if reading.time_is_up() {
                break;
            }
            if reading.is_right(blob_id, machine_id).await? {
                move_repo::renew_proof(&self.db, (machine_id, blob_id), now)
                    .await
                    .map_err(|error| failed("proof not renewed", error))?;
            }
        }
        Ok(())
    }

    /// Lets the files go that are ready, then chooses more while the disk is low. Returns how many left.
    pub async fn run(&self, now: Timestamp, good: Good) -> Result<u64, JanitorError> {
        move_repo::drop_stale(&self.db, now)
            .await
            .map_err(|error| failed("old moves not dropped", error))?;
        let left = self.finish(now, good).await?;
        self.choose(now, good).await?;
        Ok(left)
    }

    async fn finish(&self, now: Timestamp, good: Good) -> Result<u64, JanitorError> {
        let good = Good {
            heard_after: before(now, HEARD_JUST_NOW)?,
            ..good
        };
        let ready = move_repo::ready(&self.db, good, PAGE)
            .await
            .map_err(|error| failed("files ready to leave not read", error))?;
        let mut reading = Reading::new(self);
        let mut left = 0;
        for file in ready {
            if reading.time_is_up() {
                break;
            }
            let mut readable = Vec::new();
            for machine_id in file.machines {
                if reading.is_right(file.blob_id, machine_id).await? {
                    readable.push(machine_id);
                }
            }
            let leaving = Leaving {
                move_id: file.move_id,
                blob_id: file.blob_id,
                readable: &readable,
            };
            // Until its file is deleted, whatever goes wrong from here on is looked at again in the next step.
            let settled = self.settled.swap(false, Ordering::Relaxed);
            let marked = move_repo::leave(&self.db, &*self.moved, good, &leaving, now)
                .await
                .map_err(|error| failed("file not marked as moved out", error))?;
            if !marked {
                self.settled.store(settled, Ordering::Relaxed);
                continue;
            }
            // Only after the commit. A failure keeps the file and takes the mark back.
            match self.moved.drop_file(file.blob_id).await {
                Ok(()) => {
                    self.settled.store(settled, Ordering::Relaxed);
                    left += 1;
                }
                Err(error) => log_error!(
                    "a file that may leave was not deleted",
                    err = &*fault::caused("moved file not deleted", None, error)
                ),
            }
        }
        if left > 0 {
            log_info!("files left the main disk for lent computers");
        }
        Ok(left)
    }

    async fn choose(&self, now: Timestamp, good: Good) -> Result<(), JanitorError> {
        let room = self
            .moved
            .room()
            .await
            .map_err(|error| failed("room of the main disk not read", error))?;
        let Some(wanted) = wanted(room) else {
            return Ok(());
        };
        let expires_at = now
            .checked_add(MOVE_LASTS)
            .ok_or_else(super::good_repo::out_of_range)?;
        let under_way = move_repo::under_way(&self.db)
            .await
            .map_err(|error| failed("moves not read", error))?;
        let mut missing = wanted.saturating_sub(u64::try_from(under_way).unwrap_or(0));
        if missing == 0 {
            return Ok(());
        }
        let good = Good {
            heard_after: before(now, HEARD_JUST_NOW)?,
            ..good
        };
        let (old, readable) = (before(now, OLDER_THAN)?, self.moved.connected());
        let candidates = move_repo::candidates(&self.db, good, old, &readable, PAGE)
            .await
            .map_err(|error| failed("files that may leave not read", error))?;
        let mut new = NewMove::default();
        for (blob_id, stored_len) in candidates {
            if missing == 0 {
                break;
            }
            missing = missing.saturating_sub(u64::try_from(stored_len).unwrap_or(0));
            new.ids.push(new_id(&*self.clock));
            new.blobs.push(blob_id);
            new.lens.push(stored_len);
        }
        if new.ids.is_empty() {
            return Ok(());
        }
        move_repo::begin(&self.db, &new, expires_at)
            .await
            .map_err(|error| failed("moves not begun", error))
    }
}

/// Bytes that must leave, `None` while the disk has room enough.
fn wanted(room: MainRoom) -> Option<u64> {
    let share = |percent: u64| {
        let part = u128::from(room.total) * u128::from(percent) / 100;
        u64::try_from(part).unwrap_or(u64::MAX)
    };
    (room.free < share(BELOW_PERCENT)).then(|| share(UNTIL_PERCENT).saturating_sub(room.free))
}

/// Checks over the reading connections within one step: a computer that cannot be read is not asked twice.
struct Reading<'a> {
    mover: &'a Mover,
    started: MonotonicInstant,
    unreachable: HashSet<Uuid>,
}

impl<'a> Reading<'a> {
    fn new(mover: &'a Mover) -> Self {
        Reading {
            mover,
            started: mover.clock.monotonic(),
            unreachable: HashSet::new(),
        }
    }

    fn time_is_up(&self) -> bool {
        let now = self.mover.clock.monotonic();
        now.saturating_duration_since(self.started) >= READING_TIME
    }

    async fn is_right(&mut self, blob_id: Uuid, machine_id: Uuid) -> Result<bool, JanitorError> {
        if self.unreachable.contains(&machine_id) {
            return Ok(false);
        }
        let check = self.mover.moved.check_copy(blob_id, machine_id);
        let check = match tokio::time::timeout(ONE_CHECK, check).await {
            Ok(check) => check.map_err(|error| failed("copy not checked", error))?,
            Err(_) => CopyCheck::Unreachable,
        };
        if check == CopyCheck::Unreachable {
            self.unreachable.insert(machine_id);
        }
        Ok(check == CopyCheck::Right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_leave_below_15_percent_until_20_percent_are_free() {
        // Arrange
        let free = [0, 149, 150, 200, 1000];

        // Act
        let bytes = free.map(|free| wanted(MainRoom { total: 1000, free }));
        let no_disk = wanted(MainRoom { total: 0, free: 0 });

        // Assert
        assert_eq!(bytes, [Some(200), Some(51), None, None, None]);
        assert_eq!(no_disk, None);
    }
}
