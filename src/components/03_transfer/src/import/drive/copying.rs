//! The copying part of the Google Drive import job (AZ-4723): the stored plan's files, four at once (AZ-4755), each read from
//! Google (an export into memory, a binary file as a stream) and written by the folder import's `import_file`; the
//! claim renewed while a file copies. A file found `writing` after a restart is counted when its commit landed and
//! copied again otherwise. After the last file the run is `done`, or `syncing` with "Keep in sync" on (AZ-4724).
//! While it copies, its progress is announced at most once per `google_drive_progress_interval` (AZ-4725).

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;

use contracts::{
    ByteStream, DriveAccessToken, DriveRunState, FileOutcome, ImportError, NodeSelector, ReadyFile,
};
use futures_util::future::join_all;
use futures_util::lock::Mutex;
use sc_clock::MonotonicInstant;
use uuid::Uuid;

use super::file_repo::{self, OpenFile};
use super::google::GoogleError;
use super::job::{DriveImportJob, Stop, google_stop, import_stop};
use super::plan::landed;
use super::progress::{Copying, Pace};
use super::run_repo::{self, RunRow};
use super::skip_text;
use crate::import::plan::ExistingNode;
use crate::import::write;

/// What a copy does next.
enum Step {
    Copy(Box<OpenFile>),
    /// Every file left is under way in another copy.
    LastUnderWay,
    /// The run is done, syncing, paused or cancelled.
    Settled,
}

/// How many files of a run are copied at once: half of a person's open uploads (`max_open_sessions`, 8), so their own
/// uploads go on beside an import.
const FILES_AT_ONCE: usize = 4;

/// What the copies of one cycle share.
struct Copies {
    /// Held while the next file is taken, so no two copies take the same one.
    turn: Mutex<Turn>,
    /// Google's token, asked for once for all copies.
    token: Mutex<Option<DriveAccessToken>>,
    started: MonotonicInstant,
    deadline: MonotonicInstant,
    bytes_then: u64,
}

struct Turn {
    /// The ordinals of the files being copied and when each began.
    under_way: Vec<(i32, MonotonicInstant)>,
    handled: u64,
    /// Why no further file is taken.
    stop: Option<Stop>,
    pace: Pace,
}

impl DriveImportJob {
    /// Copies the run's next files, [`FILES_AT_ONCE`] at a time, until `deadline`, a pause, a cancel, a failure or the
    /// end of the plan; the files under way are finished first.
    pub(super) async fn copy(&self, run: &RunRow, deadline: MonotonicInstant) -> (Stop, u64) {
        let started = self.clock().monotonic();
        let mut pace = Pace::new(self.progress_interval);
        // The first announcement of this cycle waits for a pace: the state change before it was announced.
        pace.due(started);
        let copies = Copies {
            turn: Mutex::new(Turn {
                under_way: Vec::new(),
                handled: 0,
                stop: None,
                pace,
            }),
            token: Mutex::new(None),
            started,
            deadline,
            bytes_then: u64::try_from(run.bytes_done).unwrap_or(0),
        };
        // Polled together: a copy that holds the run's row goes on while another waits for that row.
        join_all((0..FILES_AT_ONCE).map(|_| self.copy_in_turn(run, &copies))).await;
        let turn = copies.turn.into_inner();
        (turn.stop.unwrap_or(Stop::Settled), turn.handled)
    }

    /// One of the copies at work: takes a file, copies it and takes the next, until there is none to take.
    async fn copy_in_turn(&self, run: &RunRow, copies: &Copies) {
        while let Some(file) = self.take_file(run, copies).await {
            let copied = self.copy_file(run, &file, &copies.token).await;
            let now = self.clock().monotonic();
            let mut turn = copies.turn.lock().await;
            turn.under_way
                .retain(|(ordinal, _)| *ordinal != file.ordinal);
            let announce = match copied {
                Ok(()) => {
                    turn.handled += 1;
                    turn.pace.due(now)
                }
                Err(stop) => {
                    // A failure says more than "later" or a pause.
                    if !matches!(turn.stop, Some(Stop::Failed(_) | Stop::Fault(_))) {
                        turn.stop = Some(stop);
                    }
                    false
                }
            };
            drop(turn);
            if announce {
                let copying = Copying {
                    bytes_then: copies.bytes_then,
                    elapsed: now.saturating_duration_since(copies.started),
                };
                self.announce(run.account_id, run.id, Some(copying), None)
                    .await;
            }
        }
    }

    /// The next file to copy. `None` when this cycle takes no more; after the last file of the plan the run is settled.
    async fn take_file(&self, run: &RunRow, copies: &Copies) -> Option<OpenFile> {
        let mut turn = copies.turn.lock().await;
        if turn.stop.is_some() {
            return None;
        }
        let now = self.clock().monotonic();
        // A file that began in this cycle may take hours: the other copies go on beside it.
        let long_one = turn.under_way.iter().any(|(_, at)| *at < copies.deadline);
        if now >= copies.deadline && !long_one {
            turn.stop = Some(Stop::Later);
            return None;
        }
        let under_way: Vec<i32> = turn.under_way.iter().map(|(ordinal, _)| *ordinal).collect();
        match self.next_step(run, &under_way).await {
            Ok(Step::Copy(file)) => {
                turn.under_way.push((file.ordinal, now));
                Some(*file)
            }
            Ok(Step::LastUnderWay) => None,
            Ok(Step::Settled) => {
                turn.stop = Some(Stop::Settled);
                None
            }
            Err(stop) => {
                turn.stop = Some(stop);
                None
            }
        }
    }

    async fn next_step(&self, run: &RunRow, under_way: &[i32]) -> Result<Step, Stop> {
        self.in_account(run.account_id, async |tx| {
            // Locked as `act` locks it: a pause or a cancel is never overwritten with done.
            let Some(row) = run_repo::by_id(tx, run.id, true)
                .await?
                .filter(|row| row.state == DriveRunState::Running)
            else {
                return Ok(Step::Settled);
            };
            if let Some(file) = file_repo::next_file(tx, run.id, under_way).await? {
                return Ok(Step::Copy(Box::new(file)));
            }
            if !under_way.is_empty() {
                return Ok(Step::LastUnderWay);
            }
            if row.choices.keep_in_sync && row.change_token.is_some() {
                run_repo::to_syncing(tx, run.id, self.sync_due()).await?;
            } else {
                let now = self.clock().now_utc();
                run_repo::set_state(tx, run.id, DriveRunState::Done, Some(now)).await?;
            }
            Ok(Step::Settled)
        })
        .await
    }

    /// The copies' token, asked for by the first that needs it.
    async fn shared_token(
        &self,
        account: Uuid,
        shared: &Mutex<Option<DriveAccessToken>>,
    ) -> Result<DriveAccessToken, Stop> {
        let mut held = shared.lock().await;
        if held.is_none() {
            *held = Some(self.token(account).await?);
        }
        match &*held {
            Some(token) => Ok(DriveAccessToken(token.0.clone())),
            None => Err(Stop::Later),
        }
    }

    async fn copy_file(
        &self,
        run: &RunRow,
        file: &OpenFile,
        token: &Mutex<Option<DriveAccessToken>>,
    ) -> Result<(), Stop> {
        let account = run.account_id;
        if file.writing {
            let node = self.node_at(account, file).await?;
            let replaces = file.replaces.map(|existing| existing.revision_id);
            if landed(file.mtime, replaces, node.as_ref()) {
                let copy = node.map(|node| (node.id, self.clock().now_utc()));
                return self
                    .in_account(account, async |tx| {
                        file_repo::file_done(tx, run.id, account, file, copy).await
                    })
                    .await;
            }
        } else {
            self.in_account(account, async |tx| {
                file_repo::mark_writing(tx, run.id, file.ordinal).await
            })
            .await?;
        }
        let (body, size) = match self.fetch(account, file, token).await? {
            Ok(fetched) => fetched,
            Err(reason) => {
                return self
                    .in_account(account, async |tx| {
                        file_repo::file_skipped(tx, run.id, file.ordinal, &reason).await
                    })
                    .await;
            }
        };
        let ready = ReadyFile {
            path: file.path.clone(),
            parent_id: file.parent_id,
            size,
            mtime: file.mtime,
            existing: file.replaces,
        };
        let outcome = self
            .renewing(run.id, account, self.write(account, &ready, body))
            .await?;
        let now = self.clock().now_utc();
        match outcome {
            Ok(FileOutcome::Imported) => {
                let node = self
                    .node_at(account, file)
                    .await?
                    .map(|node| (node.id, now));
                let done = OpenFile {
                    size,
                    ..file.clone()
                };
                self.in_account(account, async |tx| {
                    file_repo::file_done(tx, run.id, account, &done, node).await
                })
                .await
            }
            // The person changed the file during the run: the copy sits beside it and is not the file to compare.
            Ok(FileOutcome::ConflictCopy) => {
                let done = OpenFile {
                    size,
                    ..file.clone()
                };
                self.in_account(account, async |tx| {
                    file_repo::file_done(tx, run.id, account, &done, None).await
                })
                .await
            }
            Ok(FileOutcome::Skipped(reason)) => {
                let reason = skip_text(&reason);
                self.in_account(account, async |tx| {
                    file_repo::file_skipped(tx, run.id, file.ordinal, &reason).await
                })
                .await
            }
            Err(error) => Err(import_stop(error)),
        }
    }

    async fn write(
        &self,
        account: Uuid,
        file: &ReadyFile,
        body: ByteStream,
    ) -> Result<FileOutcome, ImportError> {
        write::import_file(
            &self.folders.uploads,
            self.clock(),
            account,
            file,
            body,
            &|_| {},
        )
        .await
    }

    /// The content of `file` and its size; `Err(reason)` when Google will not give it.
    async fn fetch(
        &self,
        account: Uuid,
        file: &OpenFile,
        shared: &Mutex<Option<DriveAccessToken>>,
    ) -> Result<Result<(ByteStream, u64), String>, Stop> {
        let taken = self.shared_token(account, shared).await?;
        let mut token = Some(DriveAccessToken(taken.0.clone()));
        let source = Arc::clone(&self.source);
        let id = file.drive_id.clone();
        let fetched = match file.export {
            Some(export) => self
                .with_token(account, &mut token, |held| {
                    let (source, id) = (Arc::clone(&source), id.clone());
                    async move {
                        let result = source.export(&held, &id, export).await;
                        (held, result)
                    }
                })
                .await?
                .map(|bytes| {
                    let size = bytes.len() as u64;
                    let body: ByteStream = Box::pin(futures_util::stream::iter([Ok(bytes)]));
                    (body, size)
                }),
            None => self
                .with_token(account, &mut token, |held| {
                    let (source, id) = (Arc::clone(&source), id.clone());
                    async move {
                        let result = source.media(&held, &id).await;
                        (held, result)
                    }
                })
                .await?
                .map(|body| (body, file.size)),
        };
        // Google refused the token and a fresh one was asked for: the other copies use it too.
        if let Some(fresh) = token.filter(|token| *token.0 != *taken.0) {
            *shared.lock().await = Some(fresh);
        }
        match fetched {
            Ok(fetched) => Ok(Ok(fetched)),
            Err(GoogleError::NotFound) => Ok(Err("removed from Google Drive".to_owned())),
            Err(GoogleError::Refused(reason)) => Ok(Err(reason)),
            Err(other) => Err(google_stop(other)),
        }
    }

    /// The live file at the planned place, as the plan sees it.
    async fn node_at(&self, account: Uuid, file: &OpenFile) -> Result<Option<ExistingNode>, Stop> {
        match file.path.last() {
            Some(name) => self.node_in(account, file.parent_id, name).await,
            None => Ok(None),
        }
    }

    /// The live node named `name` in the folder `parent`, as the plan sees it.
    pub(super) async fn node_in(
        &self,
        account: Uuid,
        parent: Uuid,
        name: &str,
    ) -> Result<Option<ExistingNode>, Stop> {
        let reader = &self.folders.reader;
        let found = reader
            .find_live_node(account, parent, name)
            .await
            .map_err(|error| Stop::Fault(Box::new(error)))?;
        let Some(found) = found else {
            return Ok(None);
        };
        let view = reader
            .get_node(account, NodeSelector::Id(found.id))
            .await
            .map_err(|error| Stop::Fault(Box::new(error)))?;
        Ok(Some(ExistingNode::from(&view)))
    }

    /// Runs `work`, renewing the run's claim every third of the lease until it completes.
    async fn renewing<T>(
        &self,
        run: Uuid,
        account: Uuid,
        work: impl Future<Output = T>,
    ) -> Result<T, Stop> {
        let mut work = pin!(work);
        let every = self.lease / 3;
        loop {
            let at = self
                .clock()
                .monotonic()
                .checked_add(every)
                .unwrap_or_else(|| self.clock().monotonic());
            let mut tick = self.clock().sleep_until_monotonic(at);
            let done = poll_fn(|cx| {
                if let Poll::Ready(out) = work.as_mut().poll(cx) {
                    return Poll::Ready(Some(out));
                }
                match tick.as_mut().poll(cx) {
                    Poll::Ready(_) => Poll::Ready(None),
                    Poll::Pending => Poll::Pending,
                }
            })
            .await;
            match done {
                Some(out) => return Ok(out),
                None => {
                    let until = self.lease_end();
                    self.in_account(account, async |tx| run_repo::renew(tx, run, until).await)
                        .await?;
                }
            }
        }
    }
}
