use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::sync::{Mutex as AsyncMutex, MutexGuard as AsyncGuard};
use uuid::Uuid;

/// What the pair worker and the change applier of one pair share. The lock covers "the file is still what the index
/// says" together with the write that follows from the answer; it is never held during a network call.
#[derive(Default)]
pub struct PairLink {
    /// Nodes the worker changed on the server since the feed was last read. A feed row of one of them may be older
    /// than that change.
    sent: Mutex<HashSet<Uuid>>,
    turn: AsyncMutex<()>,
}

impl PairLink {
    /// To be called right before the feed is read: what was sent until now is part of the answer.
    pub fn poll_starts(&self) {
        self.lock().clear();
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
