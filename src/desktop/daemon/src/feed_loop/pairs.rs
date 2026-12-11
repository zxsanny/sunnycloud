use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use crate::change_applier::{ApplierSetup, ChangeApplier};
use crate::first_sync::FirstSyncMerger;
use crate::pair_worker::{PairLink, PairServer, Run, Stop};
use crate::platform_fs::PlatformFs;

/// What the feed loop does for one pair.
pub struct FeedPair<F, S> {
    setup: Arc<ApplierSetup<F, S>>,
    /// The remote deletes of a hold the user released.
    confirmed: Mutex<BTreeSet<String>>,
    rescan: Box<dyn Fn() + Send + Sync>,
}

impl<F: PlatformFs + 'static, S: PairServer> FeedPair<F, S> {
    /// `rescan` is called after a merge: what has to be uploaded is found on disk.
    pub fn new(setup: Arc<ApplierSetup<F, S>>, rescan: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            setup,
            confirmed: Mutex::default(),
            rescan: Box::new(rescan),
        }
    }

    pub(super) fn link(&self) -> &PairLink {
        &self.setup.link
    }

    /// The merge the pair owes, else the rows it has. True when the feed has to be read again for another run.
    pub(super) async fn run(&self, run: Run) -> Result<bool, Stop> {
        let (index, pair_id) = (Arc::clone(&self.setup.index), self.setup.pair_id);
        let pair = tokio::task::spawn_blocking(move || index.get_pair(pair_id)).await??;
        if pair.ok_or(Stop::NoPair)?.merge_owed.is_some() {
            let merger = FirstSyncMerger::new(Arc::clone(&self.setup));
            let merged = merger.merge(run).await?;
            if merged {
                (self.rescan)();
            }
            return Ok(merged);
        }
        let confirmed = locked(&self.confirmed).clone();
        let applier = ChangeApplier::new(Arc::clone(&self.setup));
        let applied = applier.apply(run, confirmed.clone()).await?;
        locked(&self.confirmed).retain(|path| !confirmed.contains(path));
        Ok(applied.poll_again)
    }
}

/// The pairs the feed loop serves. A pair may be in it only after [`ChangeApplier::recover`] answered true.
pub struct FeedPairs<F, S> {
    pairs: Mutex<BTreeMap<i64, Arc<FeedPair<F, S>>>>,
    woken: Mutex<BTreeSet<i64>>,
    wake: Notify,
}

impl<F, S> Default for FeedPairs<F, S> {
    fn default() -> Self {
        Self {
            pairs: Mutex::default(),
            woken: Mutex::default(),
            wake: Notify::new(),
        }
    }
}

impl<F: PlatformFs + 'static, S: PairServer> FeedPairs<F, S> {
    pub fn add(&self, pair: FeedPair<F, S>) {
        let pair_id = pair.setup.pair_id;
        locked(&self.pairs).insert(pair_id, Arc::new(pair));
        self.wake(pair_id);
    }

    /// A run that is going goes on to its end.
    pub fn remove(&self, pair_id: i64) {
        locked(&self.pairs).remove(&pair_id);
    }

    /// The pair can do now what it could not do before (resumed, its root is back, a hold was resolved): the feed is
    /// read and the pair gets a run at once.
    pub fn wake(&self, pair_id: i64) {
        locked(&self.woken).insert(pair_id);
        self.wake.notify_one();
    }

    /// The user released these held remote deletes.
    pub fn confirm(&self, pair_id: i64, deletes: impl IntoIterator<Item = String>) {
        if let Some(pair) = self.get(pair_id) {
            locked(&pair.confirmed).extend(deletes);
            self.wake(pair_id);
        }
    }

    pub(super) async fn woken(&self) {
        self.wake.notified().await;
    }

    pub(super) fn take_woken(&self) -> BTreeSet<i64> {
        std::mem::take(&mut locked(&self.woken))
    }

    pub(super) fn ids(&self) -> BTreeSet<i64> {
        locked(&self.pairs).keys().copied().collect()
    }

    pub(super) fn get(&self, pair_id: i64) -> Option<Arc<FeedPair<F, S>>> {
        locked(&self.pairs).get(&pair_id).cloned()
    }

    pub(super) fn poll_starts(&self) {
        for pair in locked(&self.pairs).values() {
            pair.link().poll_starts();
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
