//! Dated copies of the replica database on the data server (AZ-4519, ADR-019 C3, decision D12): a copy every
//! `interval` (a day) taken from its own replica, kept `retention` (the removal delay plus 7 days, 37 by default) on
//! its own clock, so a file still waiting for removal has a copy taken before its record was deleted. Expiry waits
//! during a mass-delete stop (AC-2) and while the latest attempt failed (AC-4), which also raises the
//! `DatedCopyFailed` alarm. The decisions are here, over [`DatedCopyPorts`]; [`PgDatedCopies`] runs `pg_dump`.

mod pg;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::async_trait;
use sc_clock::{Clock, Timestamp};
use sc_observability::log_warn;

pub use pg::PgDatedCopies;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Configuration; checked against the removal delay at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatedCopySettings {
    pub interval: Duration,
    pub retention: Duration,
    /// How long after a failed copy the next attempt waits (a copy reads the whole replica).
    pub retry: Duration,
}

impl DatedCopySettings {
    /// A day, and the removal delay plus 7 days.
    pub fn for_delay(removal_delay: Duration) -> Self {
        DatedCopySettings {
            interval: DAY,
            retention: removal_delay + 7 * DAY,
            retry: Duration::from_secs(60 * 60),
        }
    }

    /// AC-1: a retention shorter than the removal delay plus one interval would remove the last copy a waiting file
    /// still needs.
    pub fn check(&self, removal_delay: Duration) -> Result<(), DatedCopySettingsError> {
        if self.interval.is_zero() {
            return Err(DatedCopySettingsError::NoInterval);
        }
        if self.retention < removal_delay + self.interval.max(DAY) {
            return Err(DatedCopySettingsError::RetentionTooShort);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DatedCopySettingsError {
    #[error("the dated copy interval is zero")]
    NoInterval,
    #[error(
        "the dated copy retention is shorter than the removal delay plus one day (or one interval)"
    )]
    RetentionTooShort,
}

/// A copy could not be listed, taken, read back or removed.
#[derive(Debug, thiserror::Error)]
#[error("{what}")]
pub struct DatedCopyError {
    pub what: &'static str,
    #[source]
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

/// The copies on this data server, by the time each was taken.
#[async_trait]
pub trait DatedCopyPorts: Send + Sync {
    async fn list(&self) -> Result<Vec<Timestamp>, DatedCopyError>;
    /// Takes a copy from the replica, reads it back, and keeps it under `at`; nothing is kept when either fails.
    async fn take(&self, at: Timestamp) -> Result<(), DatedCopyError>;
    async fn remove(&self, at: Timestamp) -> Result<(), DatedCopyError>;
}

/// What one step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DatedCopyStep {
    pub taken: Option<Timestamp>,
    pub expired: u32,
    /// The latest attempt failed: the `DatedCopyFailed` alarm.
    pub alarm: bool,
}

pub struct DatedCopyKeeper {
    ports: Arc<dyn DatedCopyPorts>,
    clock: Arc<dyn Clock>,
    settings: DatedCopySettings,
    /// When the latest attempt (list, take or remove) failed; `None` when it succeeded.
    failed_at: Mutex<Option<Timestamp>>,
}

impl DatedCopyKeeper {
    /// `settings` must have passed [`DatedCopySettings::check`].
    pub fn new(
        ports: Arc<dyn DatedCopyPorts>,
        clock: Arc<dyn Clock>,
        settings: DatedCopySettings,
    ) -> Self {
        DatedCopyKeeper {
            ports,
            clock,
            settings,
            failed_at: Mutex::new(None),
        }
    }

    /// One step of the run loop. `held` is true during a mass-delete stop, and when the stop could not be read.
    pub async fn step(&self, held: bool) -> DatedCopyStep {
        let now = self.clock.now_utc();
        let mut step = DatedCopyStep::default();
        let copies = match self.ports.list().await {
            Ok(copies) => copies,
            Err(error) => return self.failed_step(step, &error),
        };
        // A copy stamped ahead of this clock (it stepped back) is no reason to wait: a new copy is due.
        let due = copies
            .iter()
            .max()
            .is_none_or(|&newest| newest > now || age(now, newest) >= self.settings.interval);
        let retry_due = self
            .failed_at()
            .is_none_or(|failed_at| age(now, failed_at) >= self.settings.retry);
        if due && retry_due {
            if let Err(error) = self.ports.take(now).await {
                return self.failed_step(step, &error);
            }
            step.taken = Some(now);
            self.set_failed_at(None);
        }
        if held || self.failed_at().is_some() {
            step.alarm = self.failed_at().is_some();
            return step;
        }
        for at in copies {
            if age(now, at) > self.settings.retention {
                if let Err(error) = self.ports.remove(at).await {
                    return self.failed_step(step, &error);
                }
                step.expired += 1;
            }
        }
        step
    }

    fn failed_step(&self, mut step: DatedCopyStep, error: &DatedCopyError) -> DatedCopyStep {
        log_warn!(
            "dated database copy failed",
            err_code = "dated_copy_failed",
            err = error
        );
        self.set_failed_at(Some(self.clock.now_utc()));
        step.alarm = true;
        step
    }

    fn set_failed_at(&self, value: Option<Timestamp>) {
        *self
            .failed_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = value;
    }

    fn failed_at(&self) -> Option<Timestamp> {
        *self
            .failed_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// How long ago `at` was on this machine's clock; zero when it is ahead.
fn age(now: Timestamp, at: Timestamp) -> Duration {
    now.checked_duration_since(at).unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use sc_clock::ManualClock;

    use super::*;

    const START: Timestamp = Timestamp::from_unix_micros(1_800_000_000_000_000);
    const DELAY: Duration = Duration::from_secs(30 * 24 * 60 * 60);

    #[derive(Default)]
    struct Fake {
        copies: Mutex<Vec<Timestamp>>,
        fail_take: Mutex<bool>,
    }

    #[async_trait]
    impl DatedCopyPorts for Fake {
        async fn list(&self) -> Result<Vec<Timestamp>, DatedCopyError> {
            Ok(self.copies.lock().unwrap().clone())
        }
        async fn take(&self, at: Timestamp) -> Result<(), DatedCopyError> {
            if *self.fail_take.lock().unwrap() {
                return Err(DatedCopyError {
                    what: "pg_dump failed",
                    source: None,
                });
            }
            self.copies.lock().unwrap().push(at);
            Ok(())
        }
        async fn remove(&self, at: Timestamp) -> Result<(), DatedCopyError> {
            self.copies.lock().unwrap().retain(|copy| *copy != at);
            Ok(())
        }
    }

    fn keeper(fake: Arc<Fake>) -> (Arc<ManualClock>, DatedCopyKeeper) {
        let clock = Arc::new(ManualClock::new(START));
        let keeper = DatedCopyKeeper::new(fake, clock.clone(), DatedCopySettings::for_delay(DELAY));
        (clock, keeper)
    }

    fn days_before(now: Timestamp, days: u64) -> Timestamp {
        now.checked_sub(DAY * u32::try_from(days).expect("days"))
            .expect("time")
    }

    #[tokio::test]
    async fn only_copies_older_than_the_retention_expire() {
        // Arrange
        let fake = Arc::new(Fake::default());
        let (clock, keeper) = keeper(fake.clone());
        let now = clock.now_utc();
        *fake.copies.lock().unwrap() = [1, 36, 37, 38].map(|days| days_before(now, days)).to_vec();

        // Act
        let step = keeper.step(false).await;

        // Assert
        assert_eq!(step.expired, 1);
        assert_eq!(step.taken, Some(now));
        let mut left = fake.copies.lock().unwrap().clone();
        left.sort();
        assert_eq!(
            left,
            [37, 36, 1]
                .map(|days| days_before(now, days))
                .into_iter()
                .chain([now])
                .collect::<Vec<_>>()
        );
    }

    /// A file deleted on the main server at any hour is removed on the data server after the delay; a copy taken
    /// before its deletion is still kept at that moment, over four months of hourly steps.
    #[tokio::test]
    async fn a_file_waiting_for_removal_always_has_an_older_copy() {
        // Arrange
        let fake = Arc::new(Fake::default());
        let (clock, keeper) = keeper(fake.clone());
        let mut deletions = Vec::new();

        // Act and assert
        for hour in 0..(120 * 24_u64) {
            keeper.step(false).await;
            let now = clock.now_utc();
            if hour % 7 == 3 {
                deletions.push(now);
            }
            for deleted in deletions
                .iter()
                .filter(|deleted| age(now, **deleted) == DELAY)
            {
                let copies = fake.copies.lock().unwrap();
                assert!(
                    copies.iter().any(|copy| copy <= deleted),
                    "no copy older than the deletion at hour {hour}"
                );
            }
            clock.tick(Duration::from_secs(3_600));
        }
        let oldest = fake
            .copies
            .lock()
            .unwrap()
            .iter()
            .min()
            .copied()
            .expect("copies");
        assert!(
            age(clock.now_utc(), oldest)
                <= DatedCopySettings::for_delay(DELAY).retention + Duration::from_secs(3_600)
        );
    }

    #[tokio::test]
    async fn a_retention_shorter_than_the_delay_plus_a_day_is_refused() {
        // Arrange
        let short = DatedCopySettings {
            retention: DELAY + DAY - Duration::from_secs(1),
            ..DatedCopySettings::for_delay(DELAY)
        };
        let enough = DatedCopySettings {
            retention: DELAY + DAY,
            ..DatedCopySettings::for_delay(DELAY)
        };
        let no_interval = DatedCopySettings {
            interval: Duration::ZERO,
            ..DatedCopySettings::for_delay(DELAY)
        };

        // Act
        let results = [
            short.check(DELAY),
            enough.check(DELAY),
            no_interval.check(DELAY),
        ];

        // Assert
        assert_eq!(
            results,
            [
                Err(DatedCopySettingsError::RetentionTooShort),
                Ok(()),
                Err(DatedCopySettingsError::NoInterval)
            ]
        );
        assert_eq!(DatedCopySettings::for_delay(DELAY).check(DELAY), Ok(()));
    }

    #[tokio::test]
    async fn nothing_expires_during_a_mass_delete_stop() {
        // Arrange
        let fake = Arc::new(Fake::default());
        let (clock, keeper) = keeper(fake.clone());
        let old = days_before(clock.now_utc(), 40);
        *fake.copies.lock().unwrap() = vec![old];

        // Act
        let held = keeper.step(true).await;
        let released = keeper.step(false).await;

        // Assert
        assert_eq!(held.expired, 0);
        assert_eq!(released.expired, 1);
        assert!(!fake.copies.lock().unwrap().contains(&old));
    }

    #[tokio::test]
    async fn a_failed_copy_raises_the_alarm_holds_expiry_and_retries_after_the_retry_delay() {
        // Arrange
        let fake = Arc::new(Fake::default());
        let (clock, keeper) = keeper(fake.clone());
        let old = days_before(clock.now_utc(), 40);
        *fake.copies.lock().unwrap() = vec![old];
        *fake.fail_take.lock().unwrap() = true;

        // Act
        let failed = keeper.step(false).await;
        let still_failing = keeper.step(false).await;
        *fake.fail_take.lock().unwrap() = false;
        let before_retry = keeper.step(false).await;
        clock.tick(Duration::from_secs(60 * 60));
        let recovered = keeper.step(false).await;

        // Assert
        assert!(failed.alarm && still_failing.alarm);
        assert_eq!((failed.expired, still_failing.expired), (0, 0));
        assert!(
            before_retry.alarm && before_retry.taken.is_none(),
            "{before_retry:?}"
        );
        assert!(!recovered.alarm);
        assert_eq!(recovered.expired, 1);
        assert!(recovered.taken.is_some());
    }
}

#[cfg(test)]
mod clock_tests {
    use sc_clock::ManualClock;

    use super::*;

    struct Ahead(Mutex<Vec<Timestamp>>);

    #[async_trait]
    impl DatedCopyPorts for Ahead {
        async fn list(&self) -> Result<Vec<Timestamp>, DatedCopyError> {
            Ok(self.0.lock().unwrap().clone())
        }
        async fn take(&self, at: Timestamp) -> Result<(), DatedCopyError> {
            self.0.lock().unwrap().push(at);
            Ok(())
        }
        async fn remove(&self, _: Timestamp) -> Result<(), DatedCopyError> {
            Ok(())
        }
    }

    /// This machine's clock stepped back two days: a copy is still taken.
    #[tokio::test]
    async fn a_copy_stamped_ahead_of_the_clock_does_not_stop_new_copies() {
        // Arrange
        let start = Timestamp::from_unix_micros(1_800_000_000_000_000);
        let clock = Arc::new(ManualClock::new(start));
        let ahead = start.checked_add(2 * DAY).expect("time");
        let ports = Arc::new(Ahead(Mutex::new(vec![ahead])));
        let settings = DatedCopySettings::for_delay(30 * DAY);
        let keeper = DatedCopyKeeper::new(ports, clock, settings);

        // Act
        let step = keeper.step(false).await;

        // Assert
        assert_eq!(step.taken, Some(start));
    }
}
