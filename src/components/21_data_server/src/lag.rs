//! Lag evaluation for a data server's replica (AZ-4518 AC-2). Measures how far behind the copy is from log
//! positions and the data server's own clock, and sets an alarm state when it falls behind.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use contracts::async_trait;
use sc_clock::Clock;

use crate::removal::ReplicaLag;

/// The threshold before an alarm fires (AC-2: more than a minute behind).
const ALARM_THRESHOLD: Duration = Duration::from_secs(60);

/// A sample of the lag at one point in time.
#[derive(Debug, Clone)]
pub struct LagSample {
    /// How far behind the replica is, estimated from log positions and the replay rate. `None` when the standby
    /// has not reported yet.
    pub behind: Option<Duration>,
    /// The time of the last confirmed change on the data server's own clock. `None` before the first replay.
    pub last_confirmed_at: Option<sc_clock::Timestamp>,
}

/// The alarm state of one data server's lag (AC-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LagAlarm {
    /// The replica is healthy or not measurable yet. No alarm.
    Ok,
    /// The replica is behind by more than the threshold. The alarm carries the last confirmed change time.
    Behind {
        last_confirmed_at: Option<sc_clock::Timestamp>,
    },
}

/// Evaluates the replica lag and keeps the alarm state. Thread-safe; the tunnel updates it, the removal keeper
/// and the status read it.
pub struct LagEvaluator {
    clock: Arc<dyn Clock>,
    threshold: Duration,
    is_behind: AtomicBool,
    state: tokio::sync::RwLock<LagState>,
}

struct LagState {
    sample: LagSample,
    alarm: LagAlarm,
}

impl LagEvaluator {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            threshold: ALARM_THRESHOLD,
            is_behind: AtomicBool::new(true),
            state: tokio::sync::RwLock::new(LagState {
                sample: LagSample {
                    behind: None,
                    last_confirmed_at: None,
                },
                alarm: LagAlarm::Ok,
            }),
        }
    }

    #[cfg(test)]
    pub fn with_threshold(clock: Arc<dyn Clock>, threshold: Duration) -> Self {
        Self {
            clock,
            threshold,
            is_behind: AtomicBool::new(true),
            state: tokio::sync::RwLock::new(LagState {
                sample: LagSample {
                    behind: None,
                    last_confirmed_at: None,
                },
                alarm: LagAlarm::Ok,
            }),
        }
    }

    /// Update the lag from a fresh measurement. Called by the tunnel or the standby monitor.
    pub async fn update(
        &self,
        behind: Option<Duration>,
        last_confirmed_at: Option<sc_clock::Timestamp>,
    ) {
        let alarm = match behind {
            Some(d) if d > self.threshold => LagAlarm::Behind { last_confirmed_at },
            Some(_) => LagAlarm::Ok,
            None => {
                // Unknown lag: keep the previous alarm state (an idle main server with a healthy tunnel
                // never raises it — AC-2). On the first sample, stay Ok.
                self.state.read().await.alarm
            }
        };

        let is_behind = matches!(alarm, LagAlarm::Behind { .. }) || behind.is_none();
        self.is_behind.store(is_behind, Ordering::Release);

        let mut state = self.state.write().await;
        state.sample = LagSample {
            behind,
            last_confirmed_at,
        };
        state.alarm = alarm;
    }

    /// Mark as caught up (the standby reached the source).
    pub async fn caught_up(&self, at: sc_clock::Timestamp) {
        self.update(Some(Duration::ZERO), Some(at)).await;
    }

    /// Mark as unreachable (the tunnel is down or the main server cannot be reached).
    pub async fn unreachable(&self) {
        let now = self.clock.now_utc();
        let prev = self.state.read().await.sample.last_confirmed_at;
        let behind = prev.and_then(|t| now.checked_duration_since(t));
        self.update(behind, prev).await;
    }

    pub async fn sample(&self) -> LagSample {
        self.state.read().await.sample.clone()
    }

    pub async fn alarm(&self) -> LagAlarm {
        self.state.read().await.alarm
    }
}

/// Whether a data server's standby needs a fresh base copy (AC-4). The standby keeps a file that records its
/// position; when that position is past what the main server still has (the slot was invalidated because WAL
/// was recycled past `max_slot_wal_keep_size`), it cannot resume and must rebuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebuildDecision {
    /// The standby can resume from its last position.
    Resume,
    /// The standby must take a fresh base copy.
    Rebuild,
}

/// Decide whether the standby must rebuild. `slot_valid` is `false` when the slot was invalidated (the
/// data server was away past the cap) or does not exist yet (first time).
pub fn rebuild_decision(has_local_data: bool, slot_valid: bool) -> RebuildDecision {
    if !has_local_data || !slot_valid {
        RebuildDecision::Rebuild
    } else {
        RebuildDecision::Resume
    }
}

#[async_trait]
impl ReplicaLag for LagEvaluator {
    async fn behind(&self) -> bool {
        self.is_behind.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_clock::{ManualClock, Timestamp};
    use std::sync::Arc;

    fn ts(micros: i64) -> Timestamp {
        Timestamp::from_unix_micros(micros)
    }

    fn clock_at(micros: i64) -> Arc<ManualClock> {
        let clock = ManualClock::new(ts(micros));
        Arc::new(clock)
    }

    #[tokio::test]
    async fn idle_source_no_alarm() {
        let eval = LagEvaluator::with_threshold(clock_at(100_000_000), Duration::from_secs(60));
        eval.update(Some(Duration::from_secs(0)), Some(ts(100_000_000)))
            .await;

        assert_eq!(eval.alarm().await, LagAlarm::Ok);
        assert!(!eval.behind().await);
    }

    #[tokio::test]
    async fn slow_copy_raises_alarm() {
        let eval = LagEvaluator::with_threshold(clock_at(200_000_000), Duration::from_secs(60));
        let last = ts(100_000_000);
        eval.update(Some(Duration::from_secs(90)), Some(last)).await;

        assert_eq!(
            eval.alarm().await,
            LagAlarm::Behind {
                last_confirmed_at: Some(last),
            }
        );
        assert!(eval.behind().await);
    }

    #[tokio::test]
    async fn recovery_clears_alarm() {
        let eval = LagEvaluator::with_threshold(clock_at(200_000_000), Duration::from_secs(60));
        eval.update(Some(Duration::from_secs(90)), Some(ts(100_000_000)))
            .await;
        assert!(eval.behind().await);

        eval.update(Some(Duration::from_secs(1)), Some(ts(199_000_000)))
            .await;
        assert_eq!(eval.alarm().await, LagAlarm::Ok);
        assert!(!eval.behind().await);
    }

    #[tokio::test]
    async fn no_contact_counts_as_behind() {
        let eval = LagEvaluator::with_threshold(clock_at(100_000_000), Duration::from_secs(60));
        // First sample: unknown lag, no previous state → Ok, but behind() is true (unknown = behind per trait).
        assert!(eval.behind().await);
    }

    #[tokio::test]
    async fn unreachable_with_prior_contact() {
        let eval = LagEvaluator::with_threshold(clock_at(200_000_000), Duration::from_secs(60));
        eval.update(Some(Duration::from_secs(1)), Some(ts(100_000_000)))
            .await;
        assert!(!eval.behind().await);

        // 100 seconds later, still at the same clock: unreachable computes 100s behind.
        eval.unreachable().await;
        assert!(eval.behind().await);
        assert_eq!(
            eval.alarm().await,
            LagAlarm::Behind {
                last_confirmed_at: Some(ts(100_000_000)),
            }
        );
    }

    #[test]
    fn rebuild_when_slot_invalid() {
        assert_eq!(rebuild_decision(true, false), RebuildDecision::Rebuild,);
    }

    #[test]
    fn rebuild_on_first_copy() {
        assert_eq!(rebuild_decision(false, false), RebuildDecision::Rebuild,);
    }

    #[test]
    fn resume_when_healthy() {
        assert_eq!(rebuild_decision(true, true), RebuildDecision::Resume,);
    }

    #[test]
    fn rebuild_when_no_local_data() {
        assert_eq!(rebuild_decision(false, true), RebuildDecision::Rebuild,);
    }
}
