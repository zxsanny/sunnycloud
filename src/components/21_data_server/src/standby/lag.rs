//! How far this data server's copy of the main database is behind (AZ-4518 AC-2), and [`ReplicaLag`] for the removal
//! keeper (AZ-4514). Measured from log positions and this machine's own clock only, so a clock difference between the
//! machines never raises the alarm.
//!
//! A sample is the standby's own view (`pg_stat_wal_receiver`, `pg_last_wal_replay_lsn()`): whether it streams, when
//! the last message from the main server arrived (stamped by this machine's clock), the end of the main server's log
//! as that message reported it, and how far this copy has replayed. The copy is caught up at a sample when it
//! streams, a message arrived within the limit, and replay has reached the reported end. While the main server is
//! idle, the standby asks it for a reply after half `wal_receiver_timeout` without a message (30 s by default), and
//! the reply carries its log end; so an idle main server with a healthy tunnel stays caught up as long as the limit
//! is above half `wal_receiver_timeout` plus one sampling interval. The copy is behind from the last sample it was caught up at, or from the
//! start; the alarm is raised once that is more than the limit ago and clears at the next caught-up sample. The time
//! held is the copy's only state: after a restart it is behind until the first caught-up sample, so removals wait.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::async_trait;
use sc_clock::{Clock, Timestamp};

use crate::removal::ReplicaLag;

/// One reading of the local standby; a field that could not be read is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandbySample {
    /// The standby's WAL receiver is streaming from the main server.
    pub streaming: bool,
    /// When the last message from the main server arrived, by this machine's clock.
    pub last_message_at: Option<Timestamp>,
    /// The end of the main server's log as its last message reported it.
    pub main_end: Option<u64>,
    /// How far this copy has replayed.
    pub replayed: Option<u64>,
}

/// The copy's state after a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LagState {
    CaughtUp,
    Behind {
        /// The last time the copy was seen caught up, by this machine's clock; `None` since this process started.
        last_caught_up: Option<Timestamp>,
        /// How long it has been behind (since the start when it never was caught up).
        for_how_long: Duration,
        /// More than the limit behind: the `DatabaseBehind` alarm.
        alarm: bool,
    },
}

pub struct LagWatch {
    clock: Arc<dyn Clock>,
    limit: Duration,
    held: Mutex<Held>,
}

struct Held {
    started: Timestamp,
    last_caught_up: Option<Timestamp>,
    /// The time and state of the last sample.
    last: Option<(Timestamp, LagState)>,
}

impl LagWatch {
    /// `limit` is the alarm threshold (a minute, AC-2), configuration; the watch starts behind.
    pub fn new(clock: Arc<dyn Clock>, limit: Duration) -> Self {
        let started = clock.now_utc();
        LagWatch {
            clock,
            limit,
            held: Mutex::new(Held {
                started,
                last_caught_up: None,
                last: None,
            }),
        }
    }

    /// Takes one sample, `None` when the standby could not be read, and returns the state it leads to.
    pub fn observe(&self, sample: Option<&StandbySample>) -> LagState {
        let now = self.clock.now_utc();
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let state = if sample.is_some_and(|sample| self.caught_up(now, sample)) {
            held.last_caught_up = Some(now);
            LagState::CaughtUp
        } else {
            let since = held.last_caught_up.unwrap_or(held.started);
            let for_how_long = age(now, since);
            LagState::Behind {
                last_caught_up: held.last_caught_up,
                for_how_long,
                alarm: for_how_long > self.limit,
            }
        };
        held.last = Some((now, state));
        state
    }

    /// The state of the last sample; behind with the alarm when no sample was taken within the limit (the sampling
    /// stopped), as if this one had found the standby unreadable.
    pub fn state(&self) -> LagState {
        let now = self.clock.now_utc();
        let last = self
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last;
        match last {
            Some((at, state)) if age(now, at) <= self.limit => state,
            _ => self.observe(None),
        }
    }

    fn caught_up(&self, now: Timestamp, sample: &StandbySample) -> bool {
        let fresh = sample
            .last_message_at
            .is_some_and(|at| age(now, at) <= self.limit);
        let replayed_all = matches!(
            (sample.replayed, sample.main_end),
            (Some(replayed), Some(end)) if replayed >= end
        );
        sample.streaming && fresh && replayed_all
    }
}

/// How long ago `earlier` was; zero when it is ahead of `now` (this machine's clock stepped back).
fn age(now: Timestamp, earlier: Timestamp) -> Duration {
    now.checked_duration_since(earlier)
        .unwrap_or(Duration::ZERO)
}

#[async_trait]
impl ReplicaLag for LagWatch {
    /// Behind unless the last sample, taken within the limit, found the copy caught up.
    async fn behind(&self) -> bool {
        self.state() != LagState::CaughtUp
    }
}

#[cfg(test)]
mod tests {
    use sc_clock::ManualClock;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(60);
    const START: Timestamp = Timestamp::from_unix_micros(1_800_000_000_000_000);

    fn watch() -> (Arc<ManualClock>, LagWatch) {
        let clock = Arc::new(ManualClock::new(START));
        let watch = LagWatch::new(clock.clone(), LIMIT);
        (clock, watch)
    }

    fn streaming(clock: &ManualClock, main_end: u64, replayed: u64) -> StandbySample {
        StandbySample {
            streaming: true,
            last_message_at: Some(clock.now_utc()),
            main_end: Some(main_end),
            replayed: Some(replayed),
        }
    }

    fn alarm(state: LagState) -> bool {
        matches!(state, LagState::Behind { alarm: true, .. })
    }

    /// An idle main server sends only keepalives, every 30 s; the copy stays caught up for ten minutes.
    #[tokio::test]
    async fn an_idle_main_server_with_a_healthy_tunnel_never_raises_the_alarm() {
        // Arrange
        let (clock, watch) = watch();
        let keepalive = streaming(&clock, 500, 500);
        let mut states = Vec::new();

        // Act
        for second in 0..600_u64 {
            let sample = StandbySample {
                last_message_at: Some(
                    START
                        .checked_add(Duration::from_secs(second / 30 * 30))
                        .expect("time"),
                ),
                ..keepalive
            };
            states.push(watch.observe(Some(&sample)));
            clock.tick(Duration::from_secs(1));
        }

        // Assert
        assert!(states.iter().all(|state| *state == LagState::CaughtUp));
        assert!(!watch.behind().await);
    }

    #[tokio::test]
    async fn a_copy_slow_for_more_than_the_limit_raises_the_alarm_and_clears_when_caught_up() {
        // Arrange
        let (clock, watch) = watch();
        watch.observe(Some(&streaming(&clock, 100, 100)));
        let caught_up_at = clock.now_utc();

        // Act
        clock.tick(Duration::from_secs(30));
        let short = watch.observe(Some(&streaming(&clock, 900, 400)));
        clock.tick(Duration::from_secs(31));
        let long = watch.observe(Some(&streaming(&clock, 1_200, 800)));
        let behind_while_slow = watch.behind().await;
        clock.tick(Duration::from_secs(5));
        let recovered = watch.observe(Some(&streaming(&clock, 1_200, 1_200)));

        // Assert
        assert_eq!(
            short,
            LagState::Behind {
                last_caught_up: Some(caught_up_at),
                for_how_long: Duration::from_secs(30),
                alarm: false
            }
        );
        assert_eq!(
            long,
            LagState::Behind {
                last_caught_up: Some(caught_up_at),
                for_how_long: Duration::from_secs(61),
                alarm: true
            }
        );
        assert!(behind_while_slow);
        assert_eq!(recovered, LagState::CaughtUp);
        assert!(!watch.behind().await);
    }

    /// The tunnel down, the main server unreachable, or the standby unreadable: no contact is behind.
    #[tokio::test]
    async fn no_contact_raises_the_alarm_after_the_limit_with_the_last_caught_up_time() {
        // Arrange
        let (clock, watch) = watch();
        watch.observe(Some(&streaming(&clock, 100, 100)));
        let caught_up_at = clock.now_utc();
        let stale = streaming(&clock, 100, 100);
        let not_streaming = StandbySample {
            streaming: false,
            ..stale
        };

        // Act
        clock.tick(Duration::from_secs(61));
        let states = [
            watch.observe(Some(&not_streaming)),
            watch.observe(Some(&stale)),
            watch.observe(None),
        ];

        // Assert
        for state in states {
            assert_eq!(
                state,
                LagState::Behind {
                    last_caught_up: Some(caught_up_at),
                    for_how_long: Duration::from_secs(61),
                    alarm: true
                }
            );
        }
    }

    /// Only this machine's clock counts: a message stamped ahead of it (its clock stepped back) is fresh, and the
    /// main server's clock is never read.
    #[tokio::test]
    async fn a_clock_step_on_this_machine_raises_no_alarm() {
        // Arrange
        let (clock, watch) = watch();
        let ahead = StandbySample {
            last_message_at: Some(START.checked_add(Duration::from_secs(3_600)).expect("time")),
            ..streaming(&clock, 100, 100)
        };

        // Act
        let state = watch.observe(Some(&ahead));

        // Assert
        assert_eq!(state, LagState::CaughtUp);
    }

    /// After a start the copy is behind until its first caught-up sample, and the alarm waits for the limit.
    #[tokio::test]
    async fn a_new_watch_is_behind_and_alarms_only_after_the_limit() {
        // Arrange
        let (clock, watch) = watch();

        // Act
        let unknown = watch.behind().await;
        let early = watch.observe(None);
        clock.tick(Duration::from_secs(61));
        let late = watch.observe(None);

        // Assert
        assert!(unknown);
        assert!(!alarm(early));
        assert!(alarm(late));
    }

    /// Sampling that stopped is no proof of being caught up.
    #[tokio::test]
    async fn a_caught_up_state_older_than_the_limit_counts_as_behind() {
        // Arrange
        let (clock, watch) = watch();
        watch.observe(Some(&streaming(&clock, 100, 100)));

        // Act
        clock.tick(Duration::from_secs(61));
        let state = watch.state();

        // Assert
        assert!(alarm(state), "{state:?}");
        assert!(watch.behind().await);
    }
}
