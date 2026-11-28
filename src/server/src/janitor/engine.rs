use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use contracts::Janitor;
use sc_clock::{Clock, MonotonicInstant};
use sc_observability::{ReadinessCheck, field};
use thiserror::Error;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::metrics::{CycleResult, JanitorMetrics};
use super::readiness::{LoopGuard, SchedulerAlive};

#[derive(Debug, Error)]
pub enum SchedulerError {
    #[error("janitor `{0}` has a zero interval")]
    ZeroInterval(&'static str),
    #[error("the janitor scheduler was already started")]
    AlreadyStarted,
}

/// A janitor with its interval from configuration.
pub struct Scheduled {
    pub janitor: Arc<dyn Janitor>,
    pub interval: Duration,
}

/// One timer loop per janitor. A janitor's loop runs its cycles one after another, so a janitor never overlaps
/// itself; different janitors run concurrently and never wait for one another.
///
/// Each loop keeps a fixed grid: its due moments are the start, plus its offset, plus whole intervals, never
/// "woken up plus interval", so they do not drift. The offset of the janitor at list position `p` of `n` is
/// `p × shortest interval of the list / n` (position 0 has none): janitors that share an interval never fall due
/// at the same moment, and with the production intervals (whole seconds, the shortest 1 s) no two janitors do, so
/// an idle scheduler holds about one database connection at a time (AZ-3815 decision D3). A cycle that
/// overruns its next due moment is followed at once by the next cycle, and the moments it overran are skipped
/// (tokio's `MissedTickBehavior::Skip`): a backlogged janitor runs back to back and never queues a burst.
///
/// Built before the listeners, so `/readyz` can hold its `scheduler_alive` item, and started after the late
/// lists: until [`Scheduler::start`] the item is failing.
pub struct Scheduler {
    clock: Arc<dyn Clock>,
    metrics: Arc<JanitorMetrics>,
    stop: CancellationToken,
    loops: Mutex<Vec<JoinHandle<()>>>,
    running: Arc<AtomicUsize>,
    total: Arc<OnceLock<usize>>,
}

impl Scheduler {
    /// A scheduler with no loop yet.
    pub fn new(clock: Arc<dyn Clock>, metrics: Arc<JanitorMetrics>) -> Scheduler {
        Scheduler {
            clock,
            metrics,
            stop: CancellationToken::new(),
            loops: Mutex::new(Vec::new()),
            running: Arc::new(AtomicUsize::new(0)),
            total: Arc::new(OnceLock::new()),
        }
    }

    /// Starts one loop per entry on the current runtime, once. The first cycle of a janitor runs its offset
    /// plus one interval after the start: exactly one interval for the first entry of the list.
    pub fn start(&self, jobs: Vec<Scheduled>) -> Result<(), SchedulerError> {
        if let Some(job) = jobs.iter().find(|job| job.interval.is_zero()) {
            return Err(SchedulerError::ZeroInterval(job.janitor.name()));
        }
        let mut loops = self.loops.lock().unwrap_or_else(PoisonError::into_inner);
        if self.total.set(jobs.len()).is_err() {
            return Err(SchedulerError::AlreadyStarted);
        }
        let begun = self.clock.monotonic();
        let shortest = jobs
            .iter()
            .map(|job| job.interval)
            .min()
            .unwrap_or_default();
        let count = jobs.len();
        loops.extend(jobs.into_iter().enumerate().map(|(position, job)| {
            tokio::spawn(run_loop(
                job,
                begun.checked_add(stagger(shortest, position, count)),
                Arc::clone(&self.clock),
                Arc::clone(&self.metrics),
                self.stop.clone(),
                LoopGuard::new(&self.running),
            ))
        }));
        Ok(())
    }

    /// The `scheduler_alive` item for the readiness registry.
    pub fn readiness(&self) -> Arc<dyn ReadinessCheck> {
        Arc::new(SchedulerAlive::new(
            self.stop.clone(),
            Arc::clone(&self.running),
            Arc::clone(&self.total),
        ))
    }

    /// Ends the loops and waits for them. A cycle that is running finishes first (owners bound their cycles by
    /// a time budget); no cycle starts after this returns.
    pub async fn stop(&self) {
        self.stop.cancel();
        let loops = std::mem::take(&mut *self.loops.lock().unwrap_or_else(PoisonError::into_inner));
        for handle in loops {
            if let Err(error) = handle.await {
                tracing::error!(err = field::err(&error), "janitor loop ended abnormally");
            }
        }
    }
}

/// How far a janitor's grid is shifted from the start: `position × shortest / count`. Distinct positions get
/// distinct shifts below the shortest interval.
fn stagger(shortest: Duration, position: usize, count: usize) -> Duration {
    let (position, count) = (position as u128, count.max(1) as u128);
    let nanos = shortest.as_nanos() * position / count;
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

/// The first moment of the grid through `due` (`due` plus whole intervals) after `now`: the next due moment, with
/// every moment a long cycle overran skipped. `None` when it lies beyond the clock.
fn next_due(
    due: MonotonicInstant,
    interval: Duration,
    now: MonotonicInstant,
) -> Option<MonotonicInstant> {
    let steps = now.saturating_duration_since(due).as_nanos() / interval.as_nanos() + 1;
    let ahead = u64::try_from(steps.checked_mul(interval.as_nanos())?).ok()?;
    due.checked_add(Duration::from_nanos(ahead))
}

/// `origin` is the start plus the janitor's offset (`None` when it lies beyond the clock); the grid is `origin`
/// plus whole intervals. The next due moment is taken when a cycle starts, so a cycle that ran past it is
/// followed at once by the next one.
async fn run_loop(
    job: Scheduled,
    origin: Option<MonotonicInstant>,
    clock: Arc<dyn Clock>,
    metrics: Arc<JanitorMetrics>,
    stop: CancellationToken,
    _running: LoopGuard,
) {
    let name = job.janitor.name();
    let mut due = origin.and_then(|origin| origin.checked_add(job.interval));
    loop {
        let Some(at) = due else {
            tracing::error!("janitor {name} interval overflows the clock; its loop stops");
            return;
        };
        tokio::select! {
            biased;
            () = stop.cancelled() => return,
            woke = clock.sleep_until_monotonic(at) => {
                if woke.is_err() {
                    return;
                }
            }
        }
        due = next_due(at, job.interval, clock.monotonic());
        run_cycle(&job.janitor, name, clock.as_ref(), &metrics).await;
    }
}

/// Runs one cycle on its own task, so a panic surfaces as a `JoinError` instead of ending the loop.
async fn run_cycle(
    janitor: &Arc<dyn Janitor>,
    name: &'static str,
    clock: &dyn Clock,
    metrics: &JanitorMetrics,
) {
    let now = clock.now_utc();
    let task = Arc::clone(janitor);
    let result = match tokio::spawn(async move { task.run_cycle(now).await }).await {
        Ok(Ok(_)) => CycleResult::Ok,
        Ok(Err(error)) => {
            tracing::error!(err = field::err(&error), "janitor {name} cycle failed");
            CycleResult::Failed
        }
        Err(error) if error.is_panic() => {
            tracing::error!("janitor {name} cycle panicked");
            CycleResult::Failed
        }
        Err(_) => {
            tracing::error!("janitor {name} cycle was cancelled");
            CycleResult::Failed
        }
    };
    metrics.cycle_finished(name, result);
    if result == CycleResult::Ok {
        let micros = clock.now_utc().as_unix_micros();
        metrics.succeeded_at(name, micros as f64 / 1_000_000.0);
    }
}
