//! What the data server does with its standby at each step of its run loop (AZ-4518 AC-4, AC-5, AC-8; decision D26):
//! take the first base copy when there is none, start the standby when it is not running, feed the lag watch, and
//! rebuild from a fresh base copy when the main server no longer keeps the history the copy needs. The rebuild is
//! decided here, over [`StandbyPorts`]; the ports only run PostgreSQL's own programs.
//!
//! A standby that streams is never touched. One that has not streamed for `quiet_limit` (configuration, longer than a
//! reconnect takes) gets its slot probed on the main server: absent, or invalidated past `max_slot_wal_keep_size`,
//! means the copy can never catch up, so it is rebuilt and the step says so. A slot that is present still holds what
//! the copy needs (a physical slot's history moves on only when the standby confirms it), and a main server that
//! cannot be reached says nothing: both leave the copy as it is, and the standby reconnects by itself (AC-5).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::async_trait;
use sc_clock::{Clock, Timestamp};
use sc_observability::log_warn;

use super::lag::{LagWatch, StandbySample};

/// The standby as this machine sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalStandby {
    /// A base copy is in place.
    pub has_copy: bool,
    /// The standby process runs.
    pub running: bool,
    /// Its replication state, `None` when it could not be read.
    pub sample: Option<StandbySample>,
}

/// This data server's replication slot on the main server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotProbe {
    /// The slot keeps its history.
    Present,
    /// The slot exists but was invalidated: its history went past the cap.
    Lost,
    /// No such slot.
    Absent,
    /// The main server could not be asked.
    Unreachable,
}

/// Why a copy was rebuilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebuildReason {
    SlotLost,
    SlotAbsent,
}

impl RebuildReason {
    fn code(self) -> &'static str {
        match self {
            RebuildReason::SlotLost => "slot_lost",
            RebuildReason::SlotAbsent => "slot_absent",
        }
    }
}

/// What one step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandbyStep {
    Nothing,
    FirstCopy,
    Started,
    Rebuilt(RebuildReason),
}

/// A standby program failed; the next step tries again.
#[derive(Debug, thiserror::Error)]
#[error("{what}")]
pub struct StandbyError {
    pub what: &'static str,
    #[source]
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

/// PostgreSQL's own programs, run for the keeper.
#[async_trait]
pub trait StandbyPorts: Send + Sync {
    /// The standby's state; never fails (what cannot be read is `None`).
    async fn local(&self) -> LocalStandby;
    /// The slot on the main server, through the tunnel.
    async fn slot(&self) -> SlotProbe;
    /// Stops the standby, drops the slot when it exists, takes a fresh base copy with a fast checkpoint in place of
    /// the old one and starts the standby. The first copy is the same with nothing to stop or drop.
    async fn base_copy(&self) -> Result<(), StandbyError>;
    /// Starts the standby on the copy in place.
    async fn start(&self) -> Result<(), StandbyError>;
    /// A fast stop, for the data server's own shutdown (otherwise the next start runs crash recovery).
    async fn shutdown(&self) -> Result<(), StandbyError>;
}

pub struct StandbyKeeper {
    ports: Arc<dyn StandbyPorts>,
    lag: Arc<LagWatch>,
    clock: Arc<dyn Clock>,
    quiet_limit: Duration,
    /// Since when the standby has not streamed, by this machine's clock.
    quiet_since: Mutex<Option<Timestamp>>,
}

impl StandbyKeeper {
    pub fn new(
        ports: Arc<dyn StandbyPorts>,
        lag: Arc<LagWatch>,
        clock: Arc<dyn Clock>,
        quiet_limit: Duration,
    ) -> Self {
        StandbyKeeper {
            ports,
            lag,
            clock,
            quiet_limit,
            quiet_since: Mutex::new(None),
        }
    }

    /// One step of the run loop.
    pub async fn step(&self) -> Result<StandbyStep, StandbyError> {
        let local = self.ports.local().await;
        if !local.has_copy {
            self.lag.observe(None);
            self.ports.base_copy().await?;
            self.set_quiet(None);
            return Ok(StandbyStep::FirstCopy);
        }
        if !local.running {
            self.lag.observe(None);
            self.ports.start().await?;
            self.set_quiet(None);
            return Ok(StandbyStep::Started);
        }
        self.lag.observe(local.sample.as_ref());
        if local.sample.is_some_and(|sample| sample.streaming) {
            self.set_quiet(None);
            return Ok(StandbyStep::Nothing);
        }
        if !self.quiet_too_long() {
            return Ok(StandbyStep::Nothing);
        }
        let Some(reason) = rebuild_reason(self.ports.slot().await) else {
            return Ok(StandbyStep::Nothing);
        };
        log_warn!(
            "database copy rebuilt from a fresh base copy",
            err_code = reason.code()
        );
        self.ports.base_copy().await?;
        self.set_quiet(None);
        Ok(StandbyStep::Rebuilt(reason))
    }

    fn quiet_too_long(&self) -> bool {
        let now = self.clock.now_utc();
        let mut quiet_since = self
            .quiet_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let since = *quiet_since.get_or_insert(now);
        now.checked_duration_since(since)
            .is_some_and(|quiet| quiet >= self.quiet_limit)
    }

    fn set_quiet(&self, value: Option<Timestamp>) {
        *self
            .quiet_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = value;
    }
}

/// Whether the slot can no longer feed the copy.
fn rebuild_reason(slot: SlotProbe) -> Option<RebuildReason> {
    match slot {
        SlotProbe::Lost => Some(RebuildReason::SlotLost),
        SlotProbe::Absent => Some(RebuildReason::SlotAbsent),
        SlotProbe::Present | SlotProbe::Unreachable => None,
    }
}

#[cfg(test)]
mod tests {
    use sc_clock::ManualClock;

    use super::*;

    const QUIET: Duration = Duration::from_secs(120);
    const START: Timestamp = Timestamp::from_unix_micros(1_800_000_000_000_000);

    #[derive(Default)]
    struct Fake {
        local: Mutex<Option<LocalStandby>>,
        slot: Mutex<Option<SlotProbe>>,
        calls: Mutex<Vec<&'static str>>,
        fail_copy: bool,
    }

    #[async_trait]
    impl StandbyPorts for Fake {
        async fn local(&self) -> LocalStandby {
            self.local.lock().unwrap().expect("local set")
        }
        async fn slot(&self) -> SlotProbe {
            self.calls.lock().unwrap().push("slot");
            self.slot.lock().unwrap().expect("slot set")
        }
        async fn base_copy(&self) -> Result<(), StandbyError> {
            self.calls.lock().unwrap().push("base_copy");
            if self.fail_copy {
                return Err(StandbyError {
                    what: "pg_basebackup failed",
                    source: None,
                });
            }
            Ok(())
        }
        async fn start(&self) -> Result<(), StandbyError> {
            self.calls.lock().unwrap().push("start");
            Ok(())
        }
        async fn shutdown(&self) -> Result<(), StandbyError> {
            Ok(())
        }
    }

    fn keeper(fake: Arc<Fake>) -> (Arc<ManualClock>, StandbyKeeper) {
        let clock = Arc::new(ManualClock::new(START));
        let lag = Arc::new(LagWatch::new(clock.clone(), Duration::from_secs(60)));
        let keeper = StandbyKeeper::new(fake, lag, clock.clone(), QUIET);
        (clock, keeper)
    }

    fn running(streaming: bool, position: u64) -> LocalStandby {
        LocalStandby {
            has_copy: true,
            running: true,
            sample: Some(StandbySample {
                streaming,
                last_message_at: None,
                main_end: Some(position),
                replayed: Some(position),
            }),
        }
    }

    /// The standby stopped streaming more than the quiet limit ago, with the slot as given.
    async fn after_long_quiet(
        slot: SlotProbe,
    ) -> (Result<StandbyStep, StandbyError>, Vec<&'static str>) {
        let fake = Arc::new(Fake::default());
        *fake.local.lock().unwrap() = Some(running(false, 5_000));
        *fake.slot.lock().unwrap() = Some(slot);
        let (clock, keeper) = keeper(fake.clone());
        keeper.step().await.expect("first quiet step");
        clock.tick(QUIET);
        let step = keeper.step().await;
        let calls = fake.calls.lock().unwrap().clone();
        (step, calls)
    }

    #[tokio::test]
    async fn a_streaming_standby_is_never_probed_or_rebuilt() {
        // Arrange
        let fake = Arc::new(Fake::default());
        *fake.local.lock().unwrap() = Some(running(true, 5_000));
        *fake.slot.lock().unwrap() = Some(SlotProbe::Lost);
        let (clock, keeper) = keeper(fake.clone());
        let mut steps = Vec::new();

        // Act
        for _ in 0..10 {
            steps.push(keeper.step().await.expect("step"));
            clock.tick(QUIET);
        }

        // Assert
        assert!(steps.iter().all(|step| *step == StandbyStep::Nothing));
        assert!(fake.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn no_copy_takes_the_first_base_copy_and_a_stopped_standby_is_started() {
        // Arrange
        let fake = Arc::new(Fake::default());
        let (_, keeper) = keeper(fake.clone());

        // Act
        *fake.local.lock().unwrap() = Some(LocalStandby {
            has_copy: false,
            running: false,
            sample: None,
        });
        let first = keeper.step().await.expect("first copy");
        *fake.local.lock().unwrap() = Some(LocalStandby {
            running: false,
            ..running(false, 5_000)
        });
        let stopped = keeper.step().await.expect("start");

        // Assert
        assert_eq!(
            (first, stopped),
            (StandbyStep::FirstCopy, StandbyStep::Started)
        );
        assert_eq!(*fake.calls.lock().unwrap(), ["base_copy", "start"]);
    }

    #[tokio::test]
    async fn a_short_quiet_spell_does_not_probe_the_slot() {
        // Arrange
        let fake = Arc::new(Fake::default());
        *fake.local.lock().unwrap() = Some(running(false, 5_000));
        *fake.slot.lock().unwrap() = Some(SlotProbe::Lost);
        let (clock, keeper) = keeper(fake.clone());

        // Act
        let first = keeper.step().await.expect("step");
        clock.tick(QUIET - Duration::from_secs(1));
        let second = keeper.step().await.expect("step");

        // Assert
        assert_eq!(
            (first, second),
            (StandbyStep::Nothing, StandbyStep::Nothing)
        );
        assert!(fake.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_slot_lost_or_absent_rebuilds_and_says_why() {
        // Arrange
        let cases = [
            (SlotProbe::Lost, RebuildReason::SlotLost),
            (SlotProbe::Absent, RebuildReason::SlotAbsent),
        ];

        for (slot, reason) in cases {
            // Act
            let (step, calls) = after_long_quiet(slot).await;

            // Assert
            assert_eq!(
                step.expect("step"),
                StandbyStep::Rebuilt(reason),
                "{slot:?}"
            );
            assert_eq!(calls, ["slot", "base_copy"], "{slot:?}");
        }
    }

    /// The slot is present (its history moves only when the copy confirms), or the main server cannot be asked: the standby reconnects by itself.
    #[tokio::test]
    async fn a_slot_that_holds_the_history_or_an_unreachable_main_server_changes_nothing() {
        // Arrange
        let cases = [SlotProbe::Present, SlotProbe::Unreachable];

        for slot in cases {
            // Act
            let (step, calls) = after_long_quiet(slot).await;

            // Assert
            assert_eq!(step.expect("step"), StandbyStep::Nothing, "{slot:?}");
            assert_eq!(calls, ["slot"], "{slot:?}");
        }
    }

    #[tokio::test]
    async fn a_failed_rebuild_is_returned_and_tried_again_at_the_next_step() {
        // Arrange
        let fake = Arc::new(Fake {
            fail_copy: true,
            ..Fake::default()
        });
        *fake.local.lock().unwrap() = Some(running(false, 5_000));
        *fake.slot.lock().unwrap() = Some(SlotProbe::Lost);
        let (clock, keeper) = keeper(fake.clone());
        keeper.step().await.expect("first quiet step");
        clock.tick(QUIET);

        // Act
        let failed = keeper.step().await;
        let again = keeper.step().await;

        // Assert
        assert!(failed.is_err() && again.is_err());
        assert_eq!(
            *fake.calls.lock().unwrap(),
            ["slot", "base_copy", "slot", "base_copy"]
        );
    }
}
