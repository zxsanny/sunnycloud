//! Reads the change feed of the account and hands it to the pairs (14 §5 step 7).
//!
//! There is one loop, one long poll and one cursor per account. A page is stored for every pair together with the
//! cursor behind it, so a stop loses nothing. After the feed was read to its end every pair with something to do
//! gets a run of its own: the merge it owes, else the change applier. The feed is read on while the runs are going,
//! so a long download of one pair holds up neither the others nor the news.

mod pairs;
mod server;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use sc_clock::Clock;
use sync_core::SyncError;
use sync_core_proto::{ChangePage, Cursor, ResyncReason};
use tokio::task::{Id, JoinSet};

use crate::auth::Session;
use crate::local_index::{IndexError, LocalIndexStore, MergeKind};
use crate::pair_worker::{PairServer, Stop};
use crate::platform_fs::PlatformFs;
pub use pairs::{FeedPair, FeedPairs};
pub use server::FeedServer;

pub struct FeedLoop<F, S, P> {
    pub server: Arc<S>,
    pub index: Arc<LocalIndexStore>,
    pub session: Arc<Session>,
    pub clock: Arc<dyn Clock>,
    pub pairs: Arc<FeedPairs<F, P>>,
    /// How long the server may hold a poll (`Limits::longpoll_wait`). What could not be applied is tried
    /// again after this time at the latest.
    pub wait: Duration,
}

/// The runs that are going, and the pairs that need one.
#[derive(Default)]
struct Runs {
    tasks: JoinSet<Result<bool, Stop>>,
    busy: BTreeMap<Id, i64>,
    due: BTreeSet<i64>,
}

impl Runs {
    fn is_busy(&self, pair: &i64) -> bool {
        self.busy.values().any(|busy| busy == pair)
    }

    fn any_can_start(&self) -> bool {
        self.due.iter().any(|pair| !self.is_busy(pair))
    }
}

enum Event {
    Page(Result<ChangePage, SyncError>),
    /// A run ended, or a pair was woken: there may be something to do first.
    LookAgain,
}

/// How far the feed is read.
struct Position {
    cursor: Cursor,
    /// More pages follow; nothing is applied before the last one.
    more: bool,
    /// This read had rows.
    news: bool,
    /// The last try failed.
    fails: bool,
}

/// The clock shuts down, or the account is not active.
struct Ended;

impl<F: PlatformFs + 'static, S: FeedServer, P: PairServer> FeedLoop<F, S, P> {
    /// Ends when the user is signed out, here or by the server, when the account is not active any more, or when
    /// the clock shuts down. The pairs and the
    /// index stay as they are. A run that is going ends by itself; a later loop waits for it.
    pub async fn run(self) {
        if self.session.while_signed_in(self.serve()).await.is_none() {
            tracing::info!("signed out; the feed is not read any more");
        }
    }

    async fn serve(&self) -> Result<Infallible, Ended> {
        let mut at = Position {
            cursor: self.start().await?,
            more: false,
            news: false,
            fails: false,
        };
        let mut runs = Runs {
            due: self.pairs.ids(),
            ..Runs::default()
        };
        loop {
            runs.due.extend(self.pairs.take_woken());
            let hurry = at.more || runs.any_can_start();
            if !at.more {
                self.pairs.poll_starts();
            }
            let wait = if hurry { Duration::ZERO } else { self.wait };
            let event = tokio::select! {
                biased;
                Some(ended) = runs.tasks.join_next_with_id() => {
                    self.run_ended(&mut runs, ended);
                    Event::LookAgain
                }
                () = self.pairs.woken(), if !hurry => Event::LookAgain,
                page = self.server.poll_changes(at.cursor, wait) => Event::Page(page),
            };
            let Event::Page(answer) = event else { continue };
            match self.take(answer, &mut at).await {
                Ok(()) if at.more => {}
                Ok(()) => {
                    // What had to wait is tried again now and then also without news.
                    if std::mem::take(&mut at.news) || !hurry {
                        runs.due.extend(self.pairs.ids());
                    }
                    self.start_runs(&mut runs);
                }
                Err(error) => {
                    (at.more, at.news) = (false, false);
                    self.recover(error, &mut at, &mut runs).await?;
                }
            }
        }
    }

    /// Stores a page and moves the cursor behind it.
    async fn take(
        &self,
        answer: Result<ChangePage, SyncError>,
        at: &mut Position,
    ) -> Result<(), Stop> {
        let page = answer?;
        if std::mem::take(&mut at.fails) {
            tracing::info!("the feed can be read again");
        }
        let next = page.next_cursor;
        let has_rows = !page.items.is_empty();
        if has_rows || next != at.cursor {
            self.index(move |index| index.take_rows(&page.items, next))
                .await?;
        }
        at.cursor = next;
        at.news |= has_rows;
        at.more = page.has_more;
        Ok(())
    }

    /// After a failed poll: a resync when the server asks for one, else a rest.
    async fn recover(&self, error: Stop, at: &mut Position, runs: &mut Runs) -> Result<(), Ended> {
        let error = match error {
            Stop::Server(SyncError::ResyncRequired { reason }) => {
                match self.resync(Some(reason)).await {
                    Ok(head) => {
                        at.cursor = head;
                        runs.due.extend(self.pairs.ids());
                        return Ok(());
                    }
                    Err(error) => error,
                }
            }
            Stop::Server(error) if has_a_rest(&error) => {
                return self.failed(&error.into(), &mut at.fails);
            }
            error => error,
        };
        self.failed(&error, &mut at.fails)?;
        self.pause().await
    }

    /// The stored cursor. Without one every pair is merged, and the feed goes on from now.
    async fn start(&self) -> Result<Cursor, Ended> {
        let mut fails = false;
        loop {
            let found = match self.index(|index| index.cursor()).await {
                Ok(Some(cursor)) => Ok(cursor),
                Ok(None) => self.resync(None).await,
                Err(error) => Err(error),
            };
            match found {
                Ok(cursor) => return Ok(cursor),
                Err(error) => self.failed(&error, &mut fails)?,
            }
            self.pause().await?;
        }
    }

    /// The feed cannot say what changed since the cursor: every pair has to be merged. The new cursor is read before
    /// any folder is listed, so nothing falls between the two, and stored together with the merges the pairs owe.
    async fn resync(&self, reason: Option<ResyncReason>) -> Result<Cursor, Stop> {
        let head = self.server.head_cursor().await?;
        let kind = match reason {
            Some(ResyncReason::BelowPurgeHorizon) => MergeKind::FollowDeletes,
            Some(
                ResyncReason::EpochChanged
                | ResyncReason::CursorAhead
                | ResyncReason::InvalidCursor,
            )
            | None => MergeKind::KeepAll,
        };
        tracing::info!(?reason, ?kind, "every pair is compared with the server");
        self.index(move |index| index.owe_merge(kind, head)).await?;
        Ok(head)
    }

    fn start_runs(&self, runs: &mut Runs) {
        for pair_id in std::mem::take(&mut runs.due) {
            if runs.is_busy(&pair_id) {
                runs.due.insert(pair_id);
                continue;
            }
            // Removed, or still busy with a run of an earlier loop.
            let Some(pair) = self.pairs.get(pair_id) else {
                continue;
            };
            let Some(run) = pair.link().start_run() else {
                continue;
            };
            let task = runs.tasks.spawn(async move { pair.run(run).await });
            runs.busy.insert(task.id(), pair_id);
        }
    }

    fn run_ended(
        &self,
        runs: &mut Runs,
        ended: Result<(Id, Result<bool, Stop>), tokio::task::JoinError>,
    ) {
        let (id, result) = match ended {
            Ok((id, result)) => (id, result),
            Err(error) => (error.id(), Err(error.into())),
        };
        let Some(pair_id) = runs.busy.remove(&id) else {
            return;
        };
        match result {
            Ok(false) => {}
            Ok(true) => {
                runs.due.insert(pair_id);
            }
            // Tried again with the next answer of the feed.
            Err(error) => {
                tracing::warn!(pair_id, %error, "server changes wait for another try");
                self.note(&error);
            }
        }
    }

    fn failed(&self, error: &Stop, fails: &mut bool) -> Result<(), Ended> {
        if std::mem::replace(fails, true) {
            tracing::debug!(%error, "the feed still cannot be read");
        } else {
            tracing::warn!(%error, "the feed cannot be read; trying again");
        }
        self.note(error);
        match error {
            // This client asks the server nothing any more.
            Stop::Server(SyncError::Cancelled | SyncError::AccountNotActive) => Err(Ended),
            _ => Ok(()),
        }
    }

    fn note(&self, error: &Stop) {
        if let Stop::Server(error) = error {
            self.session.note_sync_error(error);
        }
    }

    async fn pause(&self) -> Result<(), Ended> {
        let now = self.clock.monotonic();
        let until = now.checked_add(self.wait).unwrap_or(now);
        let slept = self.clock.sleep_until_monotonic(until).await;
        slept.map_err(|_| Ended)
    }

    async fn index<T: Send + 'static>(
        &self,
        work: impl FnOnce(&LocalIndexStore) -> Result<T, IndexError> + Send + 'static,
    ) -> Result<T, Stop> {
        let index = Arc::clone(&self.index);
        Ok(tokio::task::spawn_blocking(move || work(&index)).await??)
    }
}

/// After these sync-core waits by itself before it sends the next poll.
fn has_a_rest(error: &SyncError) -> bool {
    matches!(
        error,
        SyncError::Transport(_)
            | SyncError::RateLimited { .. }
            | SyncError::Unexpected { .. }
            | SyncError::ProtocolViolation { .. }
    )
}
