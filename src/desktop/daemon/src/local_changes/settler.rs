//! Holds a changed path back until it stopped changing (AC-18). Pure bookkeeping: the caller brings the time
//! and what it saw on disk.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use ipc_schema::SkipReason;
use sc_clock::MonotonicInstant;

/// What a path is on disk, as far as "did it change again" needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed {
    Gone,
    File {
        size: u64,
        mtime_ns: i64,
    },
    Dir,
    /// Never synced: a link, a socket, a file that is only in a cloud.
    Skipped(SkipReason),
    /// The stat itself failed, so it is not known to be gone.
    Unreadable,
}

#[derive(Debug)]
struct Pending {
    seen: Observed,
    due: MonotonicInstant,
}

#[derive(Debug)]
pub struct Settler {
    settle: Duration,
    pending: HashMap<String, Pending>,
    by_due: BTreeSet<(MonotonicInstant, String)>,
}

impl Settler {
    pub fn new(settle: Duration) -> Self {
        Self {
            settle,
            pending: HashMap::new(),
            by_due: BTreeSet::new(),
        }
    }

    /// The path may have changed. The wait starts again only when it looks different from the last time.
    pub fn hint(&mut self, path: String, seen: Observed, now: MonotonicInstant) {
        if let Some(known) = self.pending.get(&path) {
            if known.seen == seen {
                return;
            }
            self.by_due.remove(&(known.due, path.clone()));
        }
        let due = now.checked_add(self.settle).unwrap_or(now);
        self.by_due.insert((due, path.clone()));
        self.pending.insert(path, Pending { seen, due });
    }

    pub fn next_due(&self) -> Option<MonotonicInstant> {
        self.by_due.first().map(|(due, _)| *due)
    }

    /// The paths whose wait is over. Each must be looked at once more and given to [`Self::confirm`].
    pub fn due(&self, now: MonotonicInstant) -> Vec<String> {
        self.by_due
            .iter()
            .take_while(|(due, _)| *due <= now)
            .map(|(_, path)| path.clone())
            .collect()
    }

    /// True when the path still looks as it did when its wait began: it is settled and forgotten here.
    /// Otherwise its wait starts again.
    pub fn confirm(&mut self, path: &str, seen: Observed, now: MonotonicInstant) -> bool {
        let Some(known) = self.pending.get(path) else {
            return false;
        };
        if known.seen != seen {
            self.hint(path.to_owned(), seen, now);
            return false;
        }
        self.by_due.remove(&(known.due, path.to_owned()));
        self.pending.remove(path);
        true
    }
}
