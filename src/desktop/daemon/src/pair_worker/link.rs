use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{Mutex as AsyncMutex, MutexGuard as AsyncGuard, OwnedMutexGuard};
use uuid::Uuid;

/// What the pair worker and the change applier of one pair share. The lock covers "the file is still what the index
/// says" together with the write that follows from the answer; it is never held during a network call.
#[derive(Default)]
pub struct PairLink {
    /// Nodes the worker changed on the server since the feed was last read. A feed row of one of them may be older
    /// than that change.
    sent: Mutex<HashSet<Uuid>>,
    turn: AsyncMutex<()>,
    run: Arc<AsyncMutex<()>>,
}

/// The right to apply or to merge: one run of a pair at a time.
pub struct Run {
    _held: OwnedMutexGuard<()>,
}

impl PairLink {
    /// To be called right before the feed is read: what was sent until now is part of the answer. A run that is
    /// still going works with rows from before, so for it nothing is forgotten.
    pub fn poll_starts(&self) {
        if let Ok(_idle) = self.run.try_lock() {
            self.lock().clear();
        }
    }

    /// To be called when the feed was read to its end and before it is read again. `None` while a run is going.
    pub fn start_run(&self) -> Option<Run> {
        let held = Arc::clone(&self.run).try_lock_owned().ok()?;
        Some(Run { _held: held })
    }

    /// Held during a whole pass of the worker and a whole merge: what the one does to the server or to the index
    /// makes the picture the other one works with wrong.
    pub(crate) async fn turn(&self) -> AsyncGuard<'_, ()> {
        self.turn.lock().await
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, HashSet<Uuid>> {
        self.sent.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
