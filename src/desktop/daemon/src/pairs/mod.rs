//! The running parts of every pair: what finds the local changes, what sends them, and what the feed loop does for
//! the pair. [`Pairs`] starts and stops them and passes on what the user decides.

mod access;
mod client;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sc_clock::{Clock, MonotonicInstant};
use tokio::sync::{mpsc, watch};
use tokio::task::AbortHandle;

use crate::auth::Session;
use crate::change_applier::{ApplierSetup, ChangeApplier};
use crate::delete_guard::{DeleteGuard, HeldDeletes};
use crate::feed_loop::{FeedPair, FeedPairs};
use crate::local_changes::{FrontSetup, FrontStatus, LocalChanges, Rules, RulesInvalid};
use crate::local_index::{LocalIndexStore, Pair, PairState};
use crate::locked::locked;
use crate::pair_worker::{PairLink, PairServer, PairWorker, Stop, WorkerInputs, WorkerSetup};
use crate::platform_fs::PlatformFs;
use access::{AccessProbe, watch_access};
pub use client::PairClient;

/// Settled paths wait here while the worker is busy. When it is full the scanner waits.
const SETTLED_QUEUE: usize = 1024;

#[derive(Clone, Debug)]
pub struct PairConfig {
    pub settle: Duration,
    pub rescan_interval: Duration,
    /// How often a pair without its root looks for it.
    pub root_retry: Duration,
    /// How often the system is asked whether it still lets the daemon into the root. `None` where it never
    /// refuses a folder the user owns.
    pub access_probe: Option<Duration>,
    /// `pair_id` is filled in for each pair.
    pub worker: WorkerSetup,
}

pub struct PairsSetup<F> {
    pub fs: Arc<F>,
    pub index: Arc<LocalIndexStore>,
    pub guard: Arc<DeleteGuard>,
    pub clock: Arc<dyn Clock>,
    pub session: Arc<Session>,
    pub config: PairConfig,
    /// From [`notice_wakes`](crate::local_changes::notice_wakes).
    pub resumed: watch::Receiver<Option<MonotonicInstant>>,
}

struct Running<F, S> {
    setup: Arc<ApplierSetup<F, PairClient<S>>>,
    rules: Arc<watch::Sender<Arc<Rules>>>,
    confirmed: mpsc::UnboundedSender<Vec<String>>,
    front: watch::Receiver<FrontStatus>,
    may_run: Arc<watch::Sender<bool>>,
    refused: Arc<watch::Sender<bool>>,
    task: AbortHandle,
}

impl<F, S> Drop for Running<F, S> {
    /// A pass that is going has a thread of its own: it ends at its next call of the server.
    fn drop(&mut self) {
        self.may_run.send_replace(false);
        self.task.abort();
    }
}

pub struct Pairs<F, S> {
    setup: PairsSetup<F>,
    feed: Arc<FeedPairs<F, PairClient<S>>>,
    running: Mutex<BTreeMap<i64, Running<F, S>>>,
    /// They outlive a stop: a pass that is still ending and the next start of the pair share one.
    links: Mutex<BTreeMap<i64, Arc<PairLink>>>,
    changes: watch::Sender<()>,
}

impl<F: PlatformFs + 'static, S: PairServer> Pairs<F, S> {
    pub fn new(setup: PairsSetup<F>) -> Self {
        Self {
            setup,
            feed: Arc::default(),
            running: Mutex::default(),
            links: Mutex::default(),
            changes: watch::Sender::default(),
        }
    }

    /// What the feed loop serves.
    pub fn feed(&self) -> Arc<FeedPairs<F, PairClient<S>>> {
        Arc::clone(&self.feed)
    }

    /// Tells that the [`FrontStatus`] of a pair may be another one.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    /// Starts the pair, or starts it again.
    pub fn start(&self, pair: &Pair, server: Arc<S>) -> Result<(), RulesInvalid> {
        self.stop(pair.id);
        let rules = Arc::new(Rules::parse(&pair.rules, pair.case_insensitive)?);
        let rules = Arc::new(watch::Sender::new(rules));
        let may_run = Arc::new(watch::Sender::new(pair.state != PairState::Paused));
        let setup = Arc::new(ApplierSetup {
            fs: Arc::clone(&self.setup.fs),
            server: Arc::new(PairClient {
                server,
                session: Arc::clone(&self.setup.session),
                may_run: may_run.subscribe(),
            }),
            index: Arc::clone(&self.setup.index),
            guard: Arc::clone(&self.setup.guard),
            link: Arc::clone(locked(&self.links).entry(pair.id).or_default()),
            pair_id: pair.id,
        });
        let (settled, settled_rx) = mpsc::channel(SETTLED_QUEUE);
        let (confirmed, confirmed_rx) = mpsc::unbounded_channel();
        let front = LocalChanges::new(
            Arc::clone(&self.setup.fs),
            Arc::clone(&self.setup.index),
            Arc::clone(&self.setup.clock),
            FrontSetup {
                pair_id: pair.id,
                root: PathBuf::from(&pair.local_root),
                settle: self.setup.config.settle,
                rescan_interval: self.setup.config.rescan_interval,
            },
            rules.subscribe(),
            self.setup.resumed.clone(),
            settled,
        );
        let worker = PairWorker::new(
            Arc::clone(&self.setup.fs),
            Arc::clone(&setup.server),
            Arc::clone(&self.setup.index),
            Arc::clone(&self.setup.guard),
            Arc::clone(&self.setup.clock),
            WorkerSetup {
                pair_id: pair.id,
                ..self.setup.config.worker.clone()
            },
            WorkerInputs {
                settled: settled_rx,
                confirmed: confirmed_rx,
                link: Arc::clone(&setup.link),
            },
        );
        let status = front.status();
        let refused = Arc::new(watch::Sender::new(false));
        let access = self.setup.config.access_probe.map(|every| AccessProbe {
            root: PathBuf::from(&pair.local_root),
            every,
            refused: Arc::clone(&refused),
        });
        let parts = Parts {
            access,
            regained: refused.subscribe(),
            front,
            worker,
            setup: Arc::clone(&setup),
            rules: Arc::clone(&rules),
            may_run: Arc::clone(&may_run),
            state: pair.state,
            feed: Arc::clone(&self.feed),
            changes: self.changes.clone(),
            clock: Arc::clone(&self.setup.clock),
            root_retry: self.setup.config.root_retry,
        };
        let running = Running {
            setup,
            rules,
            confirmed,
            front: status,
            may_run,
            refused,
            task: tokio::spawn(parts.run()).abort_handle(),
        };
        locked(&self.running).insert(pair.id, running);
        Ok(())
    }

    /// Nothing of the pair is started any more when this returns; a call to the server that is going is given up.
    pub fn stop(&self, pair_id: i64) {
        locked(&self.running).remove(&pair_id);
        self.feed.remove(pair_id);
    }

    pub fn stop_all(&self) {
        let running = std::mem::take(&mut *locked(&self.running));
        for pair_id in running.keys() {
            self.feed.remove(*pair_id);
        }
    }

    /// Waits for the passes a stop left in threads of their own, as the end of the daemon does.
    #[cfg(test)]
    pub(crate) async fn ended(&self) {
        let links: Vec<_> = locked(&self.links).values().cloned().collect();
        for link in links {
            while link.start_run().is_none() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            drop(link.turn().await);
        }
    }

    pub fn is_running(&self, pair_id: i64) -> bool {
        locked(&self.running).contains_key(&pair_id)
    }

    /// To be called after the rules are stored: the pair is scanned with them and compared with the server.
    pub fn set_rules(&self, pair_id: i64, rules: Rules) {
        self.with(pair_id, |running| {
            running.rules.send_replace(Arc::new(rules))
        });
        self.feed.wake(pair_id);
    }

    /// The user confirmed these held deletes. They go on when the hold has ended. False when the pair stopped.
    pub fn release(&self, pair_id: i64, held: HeldDeletes) -> bool {
        self.feed.confirm(pair_id, held.remote);
        // The worker takes them after what it is sending now.
        let sent = self.with(pair_id, |running| running.confirmed.send(held.local));
        sent.is_some_and(|sent| sent.is_ok())
    }

    /// The user wants these held deletes undone. What comes back is looked for when the hold has ended. False when
    /// the pair stopped.
    pub async fn restore(&self, pair_id: i64, held: HeldDeletes) -> Result<bool, Stop> {
        let Some(setup) = self.with(pair_id, |running| Arc::clone(&running.setup)) else {
            return Ok(false);
        };
        ChangeApplier::new(setup).restore(held).await?;
        Ok(true)
    }

    /// What every running pair found on disk.
    pub fn fronts(&self) -> BTreeMap<i64, FrontStatus> {
        let running = locked(&self.running);
        let fronts = running.iter();
        fronts
            .map(|(pair_id, running)| (*pair_id, running.front.borrow().clone()))
            .collect()
    }

    /// The pairs whose root the system refuses.
    pub fn refused(&self) -> Vec<i64> {
        let running = locked(&self.running);
        let refused = running
            .iter()
            .filter(|(_, running)| *running.refused.borrow());
        refused.map(|(pair_id, _)| *pair_id).collect()
    }

    fn with<T>(&self, pair_id: i64, read: impl FnOnce(&Running<F, S>) -> T) -> Option<T> {
        locked(&self.running).get(&pair_id).map(read)
    }
}

struct Parts<F: PlatformFs, S> {
    front: LocalChanges<F>,
    worker: PairWorker<F, PairClient<S>>,
    setup: Arc<ApplierSetup<F, PairClient<S>>>,
    rules: Arc<watch::Sender<Arc<Rules>>>,
    may_run: Arc<watch::Sender<bool>>,
    /// When the pair was started.
    state: PairState,
    feed: Arc<FeedPairs<F, PairClient<S>>>,
    changes: watch::Sender<()>,
    clock: Arc<dyn Clock>,
    root_retry: Duration,
    access: Option<AccessProbe>,
    /// Changes with the answer of `access`.
    regained: watch::Receiver<bool>,
}

impl<F: PlatformFs + 'static, S: PairServer> Parts<F, S> {
    async fn run(mut self) {
        let access = watch_access(
            Arc::clone(&self.setup.fs),
            self.access.take(),
            Arc::clone(&self.clock),
            self.changes.clone(),
        );
        tokio::join!(access, self.sync());
    }

    async fn sync(mut self) {
        let mut waited = self.regained.clone();
        let clock = Arc::clone(&self.clock);
        if !recovered(&self.setup, clock.as_ref(), self.root_retry, &mut waited).await {
            return;
        }
        let rules = Arc::clone(&self.rules);
        let rescan = move || rules.send_modify(|_| {});
        self.feed
            .add(FeedPair::new(Arc::clone(&self.setup), rescan.clone()));
        let mut status = self.front.status();
        let tell = async {
            while status.changed().await.is_ok() {
                self.changes.send_replace(());
            }
        };
        let (index, pair_id) = (Arc::clone(&self.setup.index), self.setup.pair_id);
        let active_again = || {
            rescan();
            self.feed.wake(pair_id);
        };
        let follow = follow_state(index, pair_id, self.state, &self.may_run, active_again);
        // What could not be read while the folder was refused is looked at now.
        let granted = async {
            while self.regained.changed().await.is_ok() {
                if !*self.regained.borrow_and_update() {
                    active_again();
                }
            }
        };
        tokio::join!(self.front.run(), self.worker.run(), tell, follow, granted);
    }
}

/// Stops the calls to the server while the pair is paused. `active_again` is called after every pause, hold and
/// missing root: nothing that changed meanwhile was sent.
async fn follow_state(
    index: Arc<LocalIndexStore>,
    pair_id: i64,
    mut known: PairState,
    may_run: &watch::Sender<bool>,
    active_again: impl Fn(),
) {
    let mut changes = index.changes();
    loop {
        let index = Arc::clone(&index);
        let read = tokio::task::spawn_blocking(move || index.get_pair(pair_id)).await;
        match read {
            Ok(Ok(Some(pair))) if pair.state != known => {
                known = pair.state;
                may_run.send_replace(known != PairState::Paused);
                if known == PairState::Active {
                    active_again();
                }
            }
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::error!(pair_id, %error, "the state of the pair"),
            Err(error) => tracing::error!(pair_id, %error, "the state of the pair"),
        }
        if changes.changed().await.is_err() {
            return;
        }
    }
}

/// Nothing may look at the files before that: what a stop left half done looks like a change of the user. False when
/// the daemon ends.
async fn recovered<F: PlatformFs + 'static, S: PairServer>(
    setup: &Arc<ApplierSetup<F, S>>,
    clock: &dyn Clock,
    root_retry: Duration,
    regained: &mut watch::Receiver<bool>,
) -> bool {
    let pair_id = setup.pair_id;
    let applier = ChangeApplier::new(Arc::clone(setup));
    loop {
        match applier.recover().await {
            Ok(true) => return true,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(pair_id, %error, "the pair cannot start yet; trying again")
            }
        }
        let now = clock.monotonic();
        let next = now.checked_add(root_retry).unwrap_or(now);
        tokio::select! {
            slept = clock.sleep_until_monotonic(next) => {
                if slept.is_err() {
                    return false;
                }
            }
            // The system lets the daemon in again: no reason to wait.
            Ok(()) = regained.changed() => {}
        }
    }
}
