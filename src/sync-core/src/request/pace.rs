//! The bandwidth limit: file content is sent and fetched only as fast as the host allows.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sc_clock::MonotonicInstant;
use tokio::sync::Notify;

use super::RequestPath;
use crate::error::SyncError;

const MICROS: u128 = 1_000_000;

/// All transfers of one client share it.
#[derive(Default)]
pub(super) struct Pace {
    budget: Mutex<Budget>,
    changed: Notify,
}

#[derive(Default)]
struct Budget {
    /// Bytes per second; 0 is no limit.
    rate: u64,
    /// Bytes let through that the rate has not covered yet, as of `at`.
    owed: u64,
    at: Option<MonotonicInstant>,
}

impl Budget {
    /// Lets `len` bytes through when nothing is owed, else says how long that takes. What goes through is never
    /// split, so a block goes at full speed and the rest comes after it.
    fn take(&mut self, len: u64, now: MonotonicInstant) -> Result<(), Duration> {
        self.settle(now);
        if self.owed == 0 {
            self.owed = len;
            return Ok(());
        }
        let micros = (u128::from(self.owed) * MICROS).div_ceil(u128::from(self.rate));
        Err(Duration::from_micros(
            u64::try_from(micros).unwrap_or(u64::MAX),
        ))
    }

    fn settle(&mut self, now: MonotonicInstant) {
        let passed = self
            .at
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        self.at = Some(now);
        let covered = passed.as_micros() * u128::from(self.rate) / MICROS;
        let covered = u64::try_from(covered).unwrap_or(u64::MAX);
        self.owed = if self.rate == 0 {
            0
        } else {
            self.owed.saturating_sub(covered)
        };
    }
}

impl Pace {
    fn budget(&self) -> MutexGuard<'_, Budget> {
        self.budget.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RequestPath {
    /// `bytes_per_second` counts the content of all transfers together; 0 is no limit. Also for transfers that are
    /// going.
    pub(crate) fn set_rate(&self, bytes_per_second: u64) {
        {
            let mut budget = self.pace.budget();
            budget.settle(self.clock.monotonic());
            budget.rate = bytes_per_second;
        }
        self.pace.changed.notify_waiters();
    }

    /// To be called before `len` bytes of content are sent or asked for. Never during a request: a server does not
    /// wait for a slow body.
    pub(crate) async fn wait_for_rate(&self, len: u64) -> Result<(), SyncError> {
        loop {
            let changed = self.pace.changed.notified();
            let taken = self.pace.budget().take(len, self.clock.monotonic());
            let Err(wait) = taken else { return Ok(()) };
            tokio::select! {
                waited = self.pause(wait) => waited?,
                () = changed => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sc_clock::{Clock, ManualClock, Timestamp};

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn what_was_let_through_has_to_be_covered_before_more_goes() {
        // Arrange
        let clock = ManualClock::new(Timestamp::from_unix_micros(0));
        let mut budget = Budget {
            rate: 1000,
            ..Budget::default()
        };

        // Act
        let first = budget.take(3000, clock.monotonic());
        let at_once = budget.take(10, clock.monotonic());
        clock.tick(SECOND);
        let later = budget.take(10, clock.monotonic());
        clock.tick(2 * SECOND);
        let covered = budget.take(10, clock.monotonic());

        // Assert
        assert_eq!(first, Ok(()));
        assert_eq!(at_once, Err(3 * SECOND));
        assert_eq!(later, Err(2 * SECOND));
        assert_eq!(covered, Ok(()));
    }

    #[test]
    fn without_a_limit_everything_goes_also_what_waited_for_one() {
        // Arrange
        let clock = ManualClock::new(Timestamp::from_unix_micros(0));
        let mut budget = Budget {
            rate: 1,
            owed: u64::MAX,
            at: Some(clock.monotonic()),
        };

        // Act
        let limited = budget.take(1, clock.monotonic());
        budget.rate = 0;
        let free = [(); 2].map(|()| budget.take(u64::MAX, clock.monotonic()));

        // Assert
        assert!(limited.is_err());
        assert_eq!(free, [Ok(()); 2]);
    }
}
