use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use sc_clock::{Clock, MonotonicInstant};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use super::changes::{Context, Pass, Report, Seen};
use super::link::PairLink;
use super::outcome::Stop;
use super::server::PairServer;
use crate::delete_guard::DeleteGuard;
use crate::local_changes::Rules;
use crate::local_index::{EntryState, LocalIndexStore};
use crate::platform_fs::PlatformFs;

/// Deletes that keep arriving are sent after this many quiet times at the latest.
const LONGEST_COLLECT: u32 = 15;

#[derive(Clone, Debug)]
pub struct WorkerSetup {
    pub pair_id: i64,
    /// `ServerInfo.small_file_max`: up to this size a file goes through a batch.
    pub small_file_max: u64,
    pub sparse_warn_bytes: u64,
    /// Paths that settle together are handled together.
    pub gather: Duration,
    /// Deletes wait until none came for this long. A folder is removed file by file, and the delete guard can
    /// only count what it is shown at once.
    pub delete_quiet: Duration,
    pub retry_base: Duration,
    pub retry_max: Duration,
    /// The waits between two tries of a file another program holds open.
    pub lock_retry_initial: Duration,
    pub lock_retry_max: Duration,
}

pub struct WorkerInputs {
    /// The paths of [`LocalChanges`](crate::local_changes::LocalChanges).
    pub settled: mpsc::Receiver<String>,
    /// The local deletes of a hold resolved with `ConfirmDeletes`.
    pub confirmed: mpsc::UnboundedReceiver<Vec<String>>,
    /// The one the change applier has.
    pub link: Arc<PairLink>,
}

/// Sends the local changes of one pair. [`Self::run`] ends when one of its senders is gone.
pub struct PairWorker<F, S> {
    ctx: Arc<Context<F, S>>,
    inputs: WorkerInputs,
}

/// What waits, and until when.
#[derive(Default)]
pub(super) struct Waiting {
    pub(super) changes: BTreeSet<String>,
    /// Held deletes the user released.
    confirmed: BTreeSet<String>,
    pub(super) changes_at: Option<MonotonicInstant>,
    gone: BTreeSet<String>,
    gone_since: Option<MonotonicInstant>,
    pub(super) gone_at: Option<MonotonicInstant>,
    failures: u32,
    /// Files another program holds open. They hold nothing else back.
    locked: BTreeSet<String>,
    pub(super) locked_at: Option<MonotonicInstant>,
    lock_tries: u32,
}

impl Waiting {
    /// Deletes go after the changes, so a delete that is due does not wake the worker while changes wait.
    pub(super) fn due(&self) -> Option<MonotonicInstant> {
        let first = self.changes_at.or(self.gone_at);
        first.into_iter().chain(self.locked_at).min()
    }
}

impl<F: PlatformFs + 'static, S: PairServer> PairWorker<F, S> {
    pub fn new(
        fs: Arc<F>,
        server: Arc<S>,
        index: Arc<LocalIndexStore>,
        guard: Arc<DeleteGuard>,
        clock: Arc<dyn Clock>,
        setup: WorkerSetup,
        inputs: WorkerInputs,
    ) -> Self {
        Self {
            ctx: Arc::new(Context {
                fs,
                server,
                index,
                guard,
                link: Arc::clone(&inputs.link),
                clock,
                setup,
            }),
            inputs,
        }
    }

    pub async fn run(mut self) {
        let mut waiting = Waiting::default();
        match self.unfinished() {
            Ok(paths) => waiting.changes = paths,
            Err(error) => tracing::error!(%error, "the unfinished uploads cannot be read"),
        }
        waiting.changes_at = Some(self.now());
        loop {
            let due = waiting.due();
            let clock = Arc::clone(&self.ctx.clock);
            tokio::select! {
                path = self.inputs.settled.recv() => {
                    let Some(path) = path else { return };
                    waiting.changes.insert(path);
                    self.gather(&mut waiting);
                }
                paths = self.inputs.confirmed.recv() => {
                    let Some(paths) = paths else { return };
                    waiting.confirmed.extend(paths);
                    self.gather(&mut waiting);
                }
                slept = sleep_until(clock.as_ref(), due) => if !slept { return },
            }
            let now = self.now();
            if waiting.locked_at.is_some_and(|at| at <= now) {
                self.try_locked(&mut waiting);
            }
            if waiting.changes_at.is_some_and(|at| at <= now) {
                self.changes_pass(&mut waiting).await;
            }
            if waiting.changes_at.is_none() && waiting.gone_at.is_some_and(|at| at <= now) {
                self.deletes_pass(&mut waiting).await;
            }
        }
    }

    /// What a stop or a crash left: changed files not sent yet, and not excluded since.
    fn unfinished(&self) -> Result<BTreeSet<String>, Stop> {
        let pair_id = self.ctx.setup.pair_id;
        let pair = self.ctx.index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
        let rules = match Rules::parse(&pair.rules, pair.case_insensitive) {
            Ok(rules) => rules,
            Err(error) => {
                tracing::error!(pair_id, %error, "stored rules; unfinished uploads wait for a rescan");
                return Ok(BTreeSet::new());
            }
        };
        let dirty = self
            .ctx
            .index
            .entries_in_state(pair_id, EntryState::Dirty)?
            .into_iter()
            .filter(|entry| !rules.excludes(&entry.rel_path, entry.content_hash.is_none()));
        Ok(dirty.map(|entry| entry.rel_path).collect())
    }

    fn gather(&self, waiting: &mut Waiting) {
        if waiting.changes_at.is_none() {
            waiting.changes_at = Some(self.later(self.ctx.setup.gather));
        }
    }

    /// The locked files are looked at again. While the server is away they wait with the other changes.
    pub(super) fn try_locked(&self, waiting: &mut Waiting) {
        waiting.locked_at = None;
        waiting.changes.append(&mut waiting.locked);
        if waiting.failures == 0 || waiting.changes_at.is_none() {
            waiting.changes_at = Some(self.now());
        }
    }

    fn wait_for_locks(&self, waiting: &mut Waiting, locked: BTreeSet<String>) {
        waiting.locked.extend(locked);
        if waiting.locked.is_empty() {
            waiting.lock_tries = 0;
        } else if waiting.locked_at.is_none() {
            let setup = &self.ctx.setup;
            let wait = doubled(setup.lock_retry_initial, waiting.lock_tries);
            waiting.lock_tries = waiting.lock_tries.saturating_add(1);
            waiting.locked_at = Some(self.later(wait.min(setup.lock_retry_max)));
        }
    }

    pub(super) async fn changes_pass(&self, waiting: &mut Waiting) {
        let changes = waiting.changes.clone();
        let confirmed = waiting.confirmed.clone();
        let gone = waiting.gone.clone();
        let done = self
            .pass(move |mut pass| async move {
                let report = pass.send_changes(&changes, &gone).await?;
                pass.send_deletes(&confirmed, true).await?;
                Ok(report)
            })
            .await;
        waiting.changes_at = None;
        match done {
            Ok(report) => {
                waiting.confirmed.clear();
                waiting.changes = report.again;
                self.wait_for_locks(waiting, report.locked);
                if waiting.changes.is_empty() {
                    waiting.failures = 0;
                } else {
                    waiting.changes_at = Some(self.backoff(waiting, None));
                }
                if !report.gone.is_empty() {
                    waiting.gone.extend(report.gone);
                    self.collect(waiting);
                }
            }
            Err(after) => waiting.changes_at = Some(self.backoff(waiting, after)),
        }
    }

    async fn deletes_pass(&self, waiting: &mut Waiting) {
        let gone = waiting.gone.clone();
        let done = self
            .pass(move |pass| async move {
                pass.send_deletes(&gone, false).await?;
                // A folder where a file was, or the other way round, can be created now.
                let mut report = Report::default();
                for path in gone {
                    if matches!(pass.look(&path), Seen::There(_)) && pass.entry(&path)?.is_none() {
                        let below = pass.ctx.index.entries_under(pass.pair.id, &path)?;
                        report.again.extend(below.into_iter().map(|e| e.rel_path));
                        report.again.insert(path);
                    }
                }
                Ok(report)
            })
            .await;
        match done {
            Ok(report) => {
                waiting.failures = 0;
                waiting.gone.clear();
                (waiting.gone_since, waiting.gone_at) = (None, None);
                if !report.again.is_empty() {
                    waiting.changes.extend(report.again);
                    self.gather(waiting);
                }
            }
            Err(after) => waiting.gone_at = Some(self.backoff(waiting, after)),
        }
    }

    fn collect(&self, waiting: &mut Waiting) {
        let quiet = self.ctx.setup.delete_quiet;
        let since = *waiting.gone_since.get_or_insert_with(|| self.now());
        let latest = since.checked_add(quiet * LONGEST_COLLECT).unwrap_or(since);
        waiting.gone_at = Some(self.later(quiet).min(latest));
    }

    /// Runs one pass on a blocking thread of its own. A panic there ends the pass, not the pair. `Err` is the
    /// wait the server asked for, if it did.
    async fn pass<W, R>(&self, work: W) -> Result<Report, Option<Duration>>
    where
        W: FnOnce(Pass<F, S>) -> R + Send + 'static,
        R: Future<Output = Result<Report, Stop>>,
    {
        let (ctx, runtime) = (Arc::clone(&self.ctx), Handle::current());
        let done = tokio::task::spawn_blocking(move || {
            runtime.block_on(async move {
                let link = Arc::clone(&ctx.link);
                let _turn = link.turn().await;
                match Pass::open(ctx)? {
                    Some(pass) => work(pass).await,
                    None => Ok(Report::default()),
                }
            })
        })
        .await;
        let pair_id = self.ctx.setup.pair_id;
        match done {
            Ok(Ok(report)) => Ok(report),
            Ok(Err(stop)) => {
                tracing::warn!(pair_id, error = %stop, "local changes wait for another try");
                Err(stop.retry_after())
            }
            Err(error) => {
                tracing::error!(pair_id, %error, "the pair worker failed and starts again");
                Err(None)
            }
        }
    }

    fn backoff(&self, waiting: &mut Waiting, asked: Option<Duration>) -> MonotonicInstant {
        let setup = &self.ctx.setup;
        let wait = doubled(setup.retry_base, waiting.failures);
        waiting.failures = waiting.failures.saturating_add(1);
        self.later(wait.min(setup.retry_max).max(asked.unwrap_or_default()))
    }

    fn now(&self) -> MonotonicInstant {
        self.ctx.clock.monotonic()
    }

    fn later(&self, by: Duration) -> MonotonicInstant {
        let now = self.now();
        now.checked_add(by).unwrap_or(now)
    }
}

fn doubled(base: Duration, times: u32) -> Duration {
    base.saturating_mul(2u32.saturating_pow(times.min(16)))
}

/// False when the clock shuts down. Without a time it never ends.
async fn sleep_until(clock: &dyn Clock, at: Option<MonotonicInstant>) -> bool {
    match at {
        Some(at) => clock.sleep_until_monotonic(at).await.is_ok(),
        None => std::future::pending().await,
    }
}
