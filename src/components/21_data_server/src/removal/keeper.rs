//! `RemovalKeeper`: one data server's removals (AZ-4514, D12, D13, D23). One step, in this order:
//! 1. account erasure (AC-6, AC-7): the accounts with an owners file that the replica marks as deleted lose every
//!    listed copy at once, also during a stop and whatever the clock and lag holds say;
//! 2. holds (AC-5, AC-8): a replica that is behind, unreadable, or holds no file record while the volume holds
//!    copies marks nothing and removes nothing; a main server clock further off than `clock_limit` (or unknown) only
//!    holds removals;
//! 3. marking: held copies are looked up in the replica from where the last step stopped (in memory; a restart begins
//!    at the start), at most `scan_budget` per step; a copy whose file is gone starts waiting from now on this
//!    server's own clock, a waiting copy whose file is back stops waiting (AC-2);
//! 4. the mass-deletion stop (AC-3): `threshold` waiting user files first seen within `window` (and after the last
//!    release) set the stop, which removes nothing until the admin releases it or keeps the files;
//! 5. removals (AC-1): without a stop or a hold, every waiting copy whose delay passed on this server's clock and
//!    whose file the replica still does not keep is removed.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use contracts::{DataServerRunError, Fault, RemovalStepSummary, StoredBlobs};
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_observability::log_warn;
use tokio::sync::Mutex;
use uuid::Uuid;

use super::book::{Book, Entry, MassDeleteStop};
use super::owners::{Kind, Owners};
use super::ports::{MainClockSkew, ReplicaLag};
use super::settings::{RemovalSettings, RemovalSettingsError};
use super::{erase, mark, remove};
use crate::fault;

/// What the run loop wires in (AZ-4521).
pub struct RemovalPorts {
    /// This data server's volume (04's `FileStoredBlobs`).
    pub stored: Arc<dyn StoredBlobs>,
    /// The read-only replica of the main database.
    pub replica: Db,
    pub lag: Arc<dyn ReplicaLag>,
    pub main_clock: Arc<dyn MainClockSkew>,
    /// This data server's own clock: first-seen times, the delay and the window.
    pub clock: Arc<dyn Clock>,
}

pub(super) struct Shared {
    pub data_server_id: Uuid,
    pub ports: RemovalPorts,
    pub settings: RemovalSettings,
    pub owners: Owners,
    pub book: Book,
}

/// Why a step stopped early.
pub(super) enum Failure {
    /// The replica could not be read: nothing more is decided in this step (AC-5).
    Hold(Fault),
    Unexpected(Fault),
}

impl Shared {
    /// The book's lock across processes ([`Book::lock`]), taken on the blocking pool.
    pub async fn locked(&self) -> Result<std::fs::File, Failure> {
        self.files("removal book not locked", |book, _| book.lock())
            .await
    }

    /// Runs `job` on the owners and removal files on the blocking pool.
    pub async fn files<T, F>(&self, what: &'static str, job: F) -> Result<T, Failure>
    where
        T: Send + 'static,
        F: FnOnce(&Book, &Owners) -> std::io::Result<T> + Send + 'static,
    {
        let (book, owners, id) = (self.book.clone(), self.owners.clone(), self.data_server_id);
        tokio::task::spawn_blocking(move || job(&book, &owners))
            .await
            .map_err(|error| {
                Failure::Unexpected(fault::caused("removal file task failed", Some(id), error))
            })?
            .map_err(|error| Failure::Unexpected(fault::caused(what, Some(id), error)))
    }

    /// A replica statement that failed holds the step.
    pub fn replica_failure<E>(&self, error: sc_db::RunError<E>) -> Failure
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        let error = match error {
            sc_db::RunError::Closure(error) => {
                fault::caused("removal replica not read", Some(self.data_server_id), error)
            }
            sc_db::RunError::Db(error) => {
                fault::caused("removal replica not read", Some(self.data_server_id), error)
            }
        };
        Failure::Hold(error)
    }

    /// A failure of 04 on this server's volume.
    pub fn volume_failure(&self, what: &'static str, error: contracts::BlobError) -> Failure {
        Failure::Unexpected(fault::caused(what, Some(self.data_server_id), error))
    }
}

/// The removal keeper of one data server. Its files and its position are its own, under its own data server id, so
/// several data servers never share a waiting list, a count or a stop.
pub struct RemovalKeeper {
    shared: Shared,
    /// The marking continues after this blob id; `None` starts at the first held copy.
    cursor: Mutex<Option<Uuid>>,
}

impl RemovalKeeper {
    /// `book_root` holds `<book_root>/<data_server_id>/` (the owners folder the copy engine writes, and the waiting
    /// list, the stop and the release time); it belongs on the data server's volume, outside 04's blob root. A delay
    /// below the floor is refused (AC-9).
    pub fn new(
        data_server_id: Uuid,
        book_root: &Path,
        ports: RemovalPorts,
        settings: RemovalSettings,
    ) -> Result<Self, RemovalSettingsError> {
        Ok(RemovalKeeper {
            shared: Shared {
                data_server_id,
                ports,
                settings: settings.checked()?,
                owners: Owners::new(book_root, data_server_id),
                book: Book::new(book_root, data_server_id),
            },
            cursor: Mutex::new(None),
        })
    }

    pub fn data_server_id(&self) -> Uuid {
        self.shared.data_server_id
    }

    /// One removal step. One step (or release, or keep) runs at a time.
    pub async fn removal_step(&self) -> Result<RemovalStepSummary, DataServerRunError> {
        let mut cursor = self.cursor.lock().await;
        let _book = self.shared.locked().await.map_err(unexpected)?;
        let mut summary = RemovalStepSummary::default();
        match self.step(&mut cursor, &mut summary).await {
            Ok(()) => Ok(summary),
            Err(Failure::Hold(fault)) => {
                log_warn!("removals held: replica not read", err = &*fault);
                summary.held = true;
                Ok(summary)
            }
            Err(Failure::Unexpected(fault)) => Err(DataServerRunError::Unexpected(fault)),
        }
    }

    /// The stop in force, if any (the status of AZ-4520 shows it).
    pub async fn stop(&self) -> Result<Option<MassDeleteStop>, DataServerRunError> {
        let _one = self.cursor.lock().await;
        self.shared
            .files("removal stop not read", |book, _| book.stop())
            .await
            .map_err(unexpected)
    }

    /// The admin releases the stop on this data server (AC-4; the operator command of AZ-4521): removals resume,
    /// each after its own delay, and only files seen gone from now on count towards a new stop. `false` when no stop
    /// was in force.
    pub async fn release(&self) -> Result<bool, DataServerRunError> {
        let _one = self.cursor.lock().await;
        let _book = self.shared.locked().await.map_err(unexpected)?;
        let now = self.shared.ports.clock.now_utc();
        self.shared
            .files("removal stop not released", move |book, _| {
                if book.stop()?.is_none() {
                    return Ok(false);
                }
                book.write_released(now)?;
                book.remove_stop()?;
                Ok(true)
            })
            .await
            .map_err(unexpected)
    }

    /// The admin keeps the files of a stop (the operator command of AZ-4521): every copy seen gone up to the stop is
    /// kept (never removed, never counted again, no longer kept once its file is back) and the stop ends. Returns
    /// the copies kept; 0 and nothing changed when no stop was in force.
    pub async fn keep_files(&self) -> Result<u64, DataServerRunError> {
        let _one = self.cursor.lock().await;
        let _book = self.shared.locked().await.map_err(unexpected)?;
        self.shared
            .files("removal files not kept", |book, _| {
                let Some(stop) = book.stop()? else {
                    return Ok(0);
                };
                let mut waiting = book.waiting()?;
                let mut kept = 0;
                for entry in waiting.values_mut() {
                    if !entry.kept && entry.first_seen <= stop.started_at {
                        entry.kept = true;
                        kept += 1;
                    }
                }
                book.write_waiting(&waiting)?;
                book.remove_stop()?;
                Ok(kept)
            })
            .await
            .map_err(unexpected)
    }

    async fn step(
        &self,
        cursor: &mut Option<Uuid>,
        summary: &mut RemovalStepSummary,
    ) -> Result<(), Failure> {
        let shared = &self.shared;
        let now = shared.ports.clock.now_utc();
        let (mut waiting, stop, released) = shared
            .files("removal files not read", |book, _| {
                Ok((book.waiting()?, book.stop()?, book.released()?))
            })
            .await?;
        // 1. Account erasure, before any hold.
        let before = waiting.clone();
        let erased = erase::erase_marked(shared, &mut waiting).await;
        // The waiting list loses the erased copies before their owners files go, so a cut between the two leaves
        // nothing counted that was erased.
        self.save(&before, &waiting).await?;
        let erased = erased?;
        if !erased.finalized.is_empty() {
            let accounts = erased.finalized;
            shared
                .files("owners file not removed", move |_, owners| {
                    accounts
                        .iter()
                        .try_for_each(|account| owners.remove(*account))
                })
                .await?;
        }
        summary.accounts_erased = erased.count;
        // 2. Holds.
        let lag_hold = shared.ports.lag.behind().await;
        let clock_hold = shared
            .ports
            .main_clock
            .skew()
            .await
            .is_none_or(|skew| skew > shared.settings.clock_limit);
        summary.held = stop.is_some() || lag_hold || clock_hold;
        if lag_hold {
            return Ok(());
        }
        // 3. Marking.
        let before = waiting.clone();
        let marked = mark::mark(shared, cursor, now, &mut waiting).await;
        self.save(&before, &waiting).await?;
        marked?;
        // 4. The mass-deletion stop.
        let stopped = match stop {
            Some(_) => true,
            None => self.check_stop(now, released, &waiting).await?,
        };
        summary.held |= stopped;
        if stopped || clock_hold {
            return Ok(());
        }
        // 5. Removals.
        let before = waiting.clone();
        let removed = remove::remove_due(shared, now, &mut waiting).await;
        self.save(&before, &waiting).await?;
        summary.removed = removed?;
        Ok(())
    }

    /// Sets the stop when the waiting user files first seen within the window, and after the last release, reach the
    /// threshold. Copies kept by the admin and derived files do not count.
    async fn check_stop(
        &self,
        now: Timestamp,
        released: Option<Timestamp>,
        waiting: &BTreeMap<Uuid, Entry>,
    ) -> Result<bool, Failure> {
        let settings = &self.shared.settings;
        let since = now
            .checked_sub(settings.window)
            .unwrap_or(Timestamp::from_unix_micros(i64::MIN));
        let count = waiting
            .values()
            .filter(|entry| entry.kind == Kind::User && !entry.kept)
            .filter(|entry| entry.first_seen >= since)
            .filter(|entry| released.is_none_or(|released| entry.first_seen > released))
            .count() as u64;
        if count < settings.threshold {
            return Ok(false);
        }
        let stop = MassDeleteStop {
            started_at: now,
            count,
        };
        self.shared
            .files("removal stop not written", move |book, _| {
                book.write_stop(stop)
            })
            .await?;
        log_warn!("removals stopped: mass deletion seen");
        Ok(true)
    }

    async fn save(
        &self,
        before: &BTreeMap<Uuid, Entry>,
        waiting: &BTreeMap<Uuid, Entry>,
    ) -> Result<(), Failure> {
        if before == waiting {
            return Ok(());
        }
        let waiting = waiting.clone();
        self.shared
            .files("waiting list not written", move |book, _| {
                book.write_waiting(&waiting)
            })
            .await
    }
}

fn unexpected(failure: Failure) -> DataServerRunError {
    match failure {
        Failure::Hold(fault) | Failure::Unexpected(fault) => DataServerRunError::Unexpected(fault),
    }
}
