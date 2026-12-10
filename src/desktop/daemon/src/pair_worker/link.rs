use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use uuid::Uuid;

/// What the pair worker and the change applier of one pair share. The lock covers "the file is still what the index
/// says" together with the write that follows from the answer; it is never held during a network call.
#[derive(Default)]
pub struct PairLink {
    /// Nodes the worker changed on the server since the feed was last read. A feed row of one of them may be older
    /// than that change.
    sent: Mutex<HashSet<Uuid>>,
}

impl PairLink {
    /// To be called right before the feed is read: what was sent until now is part of the answer.
    pub fn poll_starts(&self) {
        self.lock().clear();
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, HashSet<Uuid>> {
        self.sent.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
