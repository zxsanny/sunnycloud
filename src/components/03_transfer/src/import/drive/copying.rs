//! The copying part of the Google Drive import job (AZ-4723): the stored plan's files one by one, each read from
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

impl DriveImportJob {
    /// Copies the run's next files until `deadline`, a pause, a cancel or the end of the plan.
    pub(super) async fn copy(&self, run: &RunRow, deadline: MonotonicInstant) -> (Stop, u64) {
        let account = run.account_id;
        let mut token = None;
        let mut handled = 0;
        let started = self.clock().monotonic();
        let bytes_then = u64::try_from(run.bytes_done).unwrap_or(0);
        let mut pace = Pace::new(self.progress_interval);
        // The first announcement of this cycle waits for a pace: the state change before it was announced.
        pace.due(started);
        loop {
            if self.clock().monotonic() >= deadline {
                return (Stop::Later, handled);
            }
            let step = self
                .in_account(account, async |tx| {
                    // Locked as `act` locks it: a pause or a cancel is never overwritten with done.
                    let Some(row) = run_repo::by_id(tx, run.id, true)
                        .await?
                        .filter(|row| row.state == DriveRunState::Running)
                    else {
                        return Ok(None);
                    };
                    match file_repo::next_file(tx, run.id).await? {
                        Some(file) => Ok(Some(Some(file))),
                        None if row.choices.keep_in_sync && row.change_token.is_some() => {
                            run_repo::to_syncing(tx, run.id, self.sync_due()).await?;
                            Ok(Some(None))
                        }
                        None => {
                            let now = self.clock().now_utc();
                            run_repo::set_state(tx, run.id, DriveRunState::Done, Some(now)).await?;
                            Ok(Some(None))
                        }
                    }
                })
                .await;
            let file = match step {
                Ok(Some(Some(file))) => file,
                Ok(Some(None) | None) => return (Stop::Settled, handled),
                Err(stop) => return (stop, handled),
            };
            if let Err(stop) = self.copy_file(run, &file, &mut token).await {
                return (stop, handled);
            }
            handled += 1;
            let now = self.clock().monotonic();
            if pace.due(now) {
                let copying = Copying {
                    bytes_then,
                    elapsed: now.saturating_duration_since(started),
                };
                self.announce(account, run.id, Some(copying), None).await;
            }
        }
    }

    async fn copy_file(
        &self,
        run: &RunRow,
        file: &OpenFile,
        token: &mut Option<DriveAccessToken>,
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
        token: &mut Option<DriveAccessToken>,
    ) -> Result<Result<(ByteStream, u64), String>, Stop> {
        let source = Arc::clone(&self.source);
        let id = file.drive_id.clone();
        let fetched = match file.export {
            Some(export) => self
                .with_token(account, token, |held| {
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
                .with_token(account, token, |held| {
                    let (source, id) = (Arc::clone(&source), id.clone());
                    async move {
                        let result = source.media(&held, &id).await;
                        (held, result)
                    }
                })
                .await?
                .map(|body| (body, file.size)),
        };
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
