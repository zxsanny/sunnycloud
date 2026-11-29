//! PT-12-2 (AZ-3815 AC-4, AC-68) in the composition root: the scheduler's own cost at idle. The production janitor
//! list (`root::Janitors`, every interval at its product default) runs over a real PostgreSQL 18 database holding 20
//! active accounts (account, identity, quota, feed, root folder and a live session each) and nothing due.
//!
//! - Queries per idle cycle: each janitor's `run_cycle` three times in a row; the data statements sqlx logged for
//!   each (`sc_testdb::statements`: without `sc_db`'s scope `set_config` and the transaction control).
//! - The real `Scheduler` over 10 minutes of a manual clock moved to each due moment of every janitor's grid in turn
//!   (the start, plus `position × shortest interval / janitors`, plus whole intervals: decision D3), every janitor
//!   wrapped so the wall time of each cycle is measured: the cycle p95. Meanwhile the superuser samples the API
//!   role's sessions that are active or in a transaction (`pg_stat_activity`, as PT-07-1 does): the most at once,
//!   above the count before the scheduler started, is the scheduler's connections in use. (The sqlx pool's size
//!   would read high: it counts a connection on its way back as in use.)
//!
//! The counts hold on any host and are asserted here against their failure thresholds (10 statements, 2
//! connections). The cycle p95 is a timing result (environment.md, C-REF): printed here, asserted only by the
//! ignored case on REF-SRV:
//! `cargo test --release -p sunnycloud-server --test scheduler_overhead -- --ignored --nocapture`.
//! The API container's CPU over 10 idle minutes is the stack half
//! (`tests/consumer/suites/operator_cli/test_pt_12_2_scheduler_overhead.py`).
//! The connection count is a lower bound: the manual clock lets each due moment's cycles finish before the next
//! tick, so a cycle that outlasts the gap to the next offset is not seen overlapping, and a 1 ms sample can miss a
//! peak shorter than that. It can pass falsely, never fail falsely.

mod janitor_support;
mod root_support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use contracts::{CycleStats, Janitor, JanitorError, async_trait};
use janitor_support::{locked, metrics, start_scheduler, wait_until};
use root_support::Root;
use sc_clock::{CancellationToken, Clock, ManualClock, SystemClock, Timestamp};
use sc_testdb::statements::StatementLog;
use sqlx::{Connection, PgConnection};
use sunnycloud_server::janitor::{JanitorMetrics, Scheduled};
use sunnycloud_server::root::Janitors;

const ACCOUNTS: usize = 20;
const IDLE_CYCLES_PER_JANITOR: usize = 3;
const WINDOW: Duration = Duration::from_secs(600);
const STATEMENTS_TARGET: usize = 3;
const STATEMENTS_FAIL: usize = 10;
const P95_TARGET: Duration = Duration::from_millis(20);
const P95_FAIL: Duration = Duration::from_millis(100);
const CONNECTIONS_MAX: i64 = 2;
const ACTIVE_SESSIONS: &str = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
     AND usename = 'sunnycloud' AND state <> 'idle'";
const SAMPLE_EVERY: Duration = Duration::from_millis(1);

/// What one run measured.
struct Overhead {
    /// The most data statements one idle cycle of the janitor ran, per janitor in list order.
    idle_statements: Vec<(&'static str, usize)>,
    /// Name, wall time and success of every cycle the scheduler ran in the window, in finishing order.
    cycles: Vec<(&'static str, Duration, bool)>,
    most_in_flight: usize,
    window_statements: usize,
    /// API-role sessions active or in a transaction before the scheduler started, and the most at once after.
    active_before: i64,
    active_peak: i64,
}

#[derive(Default)]
struct Cycles {
    in_flight: AtomicUsize,
    most_in_flight: AtomicUsize,
    done: Mutex<Vec<(&'static str, Duration, bool)>>,
}

/// A production janitor with the wall time of each cycle recorded; the cycle itself is the janitor's own.
struct Measured {
    inner: Arc<dyn Janitor>,
    cycles: Arc<Cycles>,
}

#[async_trait]
impl Janitor for Measured {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    async fn run_cycle(&self, now: Timestamp) -> Result<CycleStats, JanitorError> {
        let running = self.cycles.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.cycles
            .most_in_flight
            .fetch_max(running, Ordering::SeqCst);
        let started = Instant::now();
        let result = self.inner.run_cycle(now).await;
        let took = started.elapsed();
        self.cycles.in_flight.fetch_sub(1, Ordering::SeqCst);
        locked(&self.cycles.done).push((self.inner.name(), took, result.is_ok()));
        result
    }
}

/// Active accounts as sign-in and the lifecycle hooks leave them, with a session that is far from expiring.
async fn seed_active_accounts(root: &Root) {
    // The time comes from the clock, never from SQL `now()` (`scripts/ci/check-no-sql-now.sh`).
    let at = format!(
        "to_timestamp({} / 1000000.0)",
        SystemClock::new().now_utc().as_unix_micros()
    );
    let mut sql = String::new();
    for n in 1..=ACCOUNTS {
        let id = format!("00000000-0000-0000-0000-0000000012{n:02}");
        sql.push_str(&format!(
            "INSERT INTO accounts (id, state, created_at, display_name, role) \
             VALUES ('{id}', 'active', {at}, 'PT-12-2 {n}', 'user'); \
             INSERT INTO identities (id, account_id, provider, provider_user_id, email_verified, created_at, last_login_at) \
             VALUES ('00000000-0000-0000-0000-0000000013{n:02}', '{id}', 'oidc', 'pt-12-2-{n}', false, {at}, {at}); \
             INSERT INTO quota (account_id) VALUES ('{id}'); \
             INSERT INTO account_feeds (account_id, epoch) VALUES ('{id}', 1); \
             INSERT INTO nodes (id, account_id, parent_id, kind, name, name_key, name_key_version, created_at, updated_at) \
             VALUES ('00000000-0000-0000-0000-0000000014{n:02}', '{id}', NULL, 'folder', '', '', 1, {at}, {at}); \
             INSERT INTO sessions (id, account_id, client_kind, label, token_hash, access_expires_at, refresh_hash, \
             refresh_expires_at, created_at, last_seen_at) \
             VALUES ('00000000-0000-0000-0000-0000000015{n:02}', '{id}', 'web', 'pt-12-2', \
             sha256('access {n}'::bytea), {at} + interval '1 hour', sha256('refresh {n}'::bytea), \
             {at} + interval '30 days', {at}, {at}); "
        ));
    }
    root.db.admin_exec(&sql).await;
}

async fn active_sessions(conn: &mut PgConnection) -> i64 {
    sqlx::query_scalar(ACTIVE_SESSIONS)
        .fetch_one(conn)
        .await
        .expect("read pg_stat_activity")
}

/// The most API-role sessions active or in a transaction at once until `stop`, sampled on the test thread between
/// the cycles' own awaits.
async fn peak_active(mut conn: PgConnection, stop: CancellationToken) -> i64 {
    let mut ticker = tokio::time::interval(SAMPLE_EVERY);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut peak = 0;
    loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => break,
            _ = ticker.tick() => {}
        }
        peak = peak.max(active_sessions(&mut conn).await);
    }
    conn.close().await.expect("close the sampler");
    peak
}

/// Every due moment of the window with the number of janitors due then, in time order: the grid of each loop
/// (decision D3).
fn due_moments(intervals: &[Duration]) -> Vec<(Duration, usize)> {
    let shortest = intervals
        .iter()
        .copied()
        .min()
        .expect("janitors")
        .as_nanos();
    let count = intervals.len() as u128;
    let mut moments = std::collections::BTreeMap::new();
    for (position, interval) in (0u128..).zip(intervals) {
        let offset =
            Duration::from_nanos(u64::try_from(shortest * position / count).expect("in range"));
        let mut due = offset + *interval;
        while due <= WINDOW {
            *moments.entry(due).or_insert(0) += 1;
            due += *interval;
        }
    }
    moments.into_iter().collect()
}

async fn measure() -> Overhead {
    let root = Root::with_intervals(&[]).await;
    seed_active_accounts(&root).await;
    let log = StatementLog::install();
    let janitors = root.services.get::<Janitors>().await.expect("janitors");
    let intervals: Vec<Duration> = janitors.0.iter().map(|job| job.interval).collect();

    let now = SystemClock::new().now_utc();
    let mut idle_statements = Vec::new();
    for job in &janitors.0 {
        let mut most = 0;
        for _ in 0..IDLE_CYCLES_PER_JANITOR {
            log.take();
            if let Err(error) = job.janitor.run_cycle(now).await {
                panic!("idle cycle of {} failed: {error}", job.janitor.name());
            }
            most = most.max(log.take_data_statements().len());
        }
        idle_statements.push((job.janitor.name(), most));
    }

    let clock = Arc::new(ManualClock::new(now));
    let cycles = Arc::new(Cycles::default());
    let jobs = janitors
        .0
        .iter()
        .map(|job| Scheduled {
            janitor: Arc::new(Measured {
                inner: Arc::clone(&job.janitor),
                cycles: Arc::clone(&cycles),
            }),
            interval: job.interval,
        })
        .collect();
    let registry = metrics();
    let janitor_metrics = Arc::new(JanitorMetrics::new(&registry).expect("janitor families"));
    let mut sampler = root.db.admin().await;
    let active_before = active_sessions(&mut sampler).await;
    let stop = CancellationToken::new();
    let peak = tokio::spawn(peak_active(sampler, stop.clone()));
    let scheduler =
        start_scheduler(clock.clone(), janitor_metrics, jobs).expect("scheduler starts");
    log.take();
    let (mut position, mut due) = (Duration::ZERO, 0);
    for (moment, janitors_due) in due_moments(&intervals) {
        clock.tick(moment - position);
        position = moment;
        due += janitors_due;
        wait_until("the cycles due at this moment", || {
            locked(&cycles.done).len() == due
        })
        .await;
    }
    scheduler.stop().await;
    stop.cancel();
    let active_peak = peak.await.expect("the sampler");
    let window_statements = log
        .take_data_statements()
        .into_iter()
        .filter(|sql| sql != ACTIVE_SESSIONS)
        .count();
    let cycles_run = std::mem::take(&mut *locked(&cycles.done));
    let most_in_flight = cycles.most_in_flight.load(Ordering::SeqCst);
    drop(janitors);
    root.finish().await;
    Overhead {
        idle_statements,
        cycles: cycles_run,
        most_in_flight,
        window_statements,
        active_before,
        active_peak,
    }
}

fn p95(cycles: &[(&'static str, Duration, bool)]) -> Duration {
    let mut times: Vec<Duration> = cycles.iter().map(|(_, took, _)| *took).collect();
    assert!(!times.is_empty(), "no cycle ran in the window");
    times.sort_unstable();
    times[(times.len() * 95 / 100).min(times.len() - 1)]
}

fn verdict<T: PartialOrd>(value: &T, target: &T, fail: &T) -> &'static str {
    if value <= target {
        "PASS"
    } else if value <= fail {
        "TARGET-MISSED"
    } else {
        "FAIL"
    }
}

/// CPU model and logical CPUs, printed with the numbers (every perf report names its host).
fn host() -> String {
    match std::fs::read_to_string("/proc/cpuinfo") {
        Ok(info) => {
            let model = info
                .lines()
                .find_map(|line| line.strip_prefix("model name"))
                .and_then(|rest| rest.split_once(':'))
                .map_or("unknown CPU model", |(_, model)| model.trim());
            let logical = info
                .lines()
                .filter(|line| line.starts_with("processor"))
                .count();
            format!("{model}, {logical} logical CPUs")
        }
        Err(error) => format!("unknown host ({error})"),
    }
}

/// One line per metric with its verdict against target and failure threshold, before any assertion.
fn report(run: &Overhead) -> (usize, Duration) {
    let (busiest, most) = run
        .idle_statements
        .iter()
        .copied()
        .max_by_key(|(_, count)| *count)
        .expect("the production list has janitors");
    let p95 = p95(&run.cycles);
    println!("PT-12-2 host: {}", host());
    println!(
        "PT-12-2 data statements per idle cycle, by janitor: {:?}",
        run.idle_statements
    );
    println!(
        "PT-12-2 data statements per idle cycle, most ({busiest}) {most}: {} (target {STATEMENTS_TARGET}, fail above {STATEMENTS_FAIL})",
        verdict(&most, &STATEMENTS_TARGET, &STATEMENTS_FAIL)
    );
    println!(
        "PT-12-2 {} cycles in {:?} at production intervals, {} data statements, at most {} at once",
        run.cycles.len(),
        WINDOW,
        run.window_statements,
        run.most_in_flight
    );
    println!(
        "PT-12-2 cycle p95 {p95:?}: {} (target {P95_TARGET:?}, fail above {P95_FAIL:?}; a bound on REF-SRV only)",
        verdict(&p95, &P95_TARGET, &P95_FAIL)
    );
    println!(
        "PT-12-2 scheduler connections in use {} ({} active before it started): {} (at most {CONNECTIONS_MAX})",
        run.active_peak - run.active_before,
        run.active_before,
        verdict(
            &(run.active_peak - run.active_before),
            &CONNECTIONS_MAX,
            &CONNECTIONS_MAX
        )
    );
    (most, p95)
}

#[tokio::test]
async fn pt_12_2_idle_cycles_run_at_most_10_statements_on_at_most_2_connections() {
    // Arrange: the production janitors over 20 active accounts with nothing due (`measure`).

    // Act
    let run = measure().await;

    // Assert
    let (most, _) = report(&run);
    assert!(most <= STATEMENTS_FAIL, "{:?}", run.idle_statements);
    let failed: Vec<_> = run.cycles.iter().filter(|(_, _, ok)| !ok).collect();
    assert!(failed.is_empty(), "failed cycles: {failed:?}");
    let in_use = run.active_peak - run.active_before;
    assert!(
        in_use <= CONNECTIONS_MAX,
        "the scheduler had {in_use} connections in use at once"
    );
}

#[tokio::test]
#[ignore = "NOT-RUN(HW-REF): cycle p95 <= 100 ms (target 20 ms) counts on REF-SRV only (environment.md, C-REF)"]
async fn pt_12_2_idle_cycle_p95_stays_within_100_ms_on_the_reference_server() {
    // Arrange: as the functional case (`measure`).

    // Act
    let run = measure().await;

    // Assert
    let (_, p95) = report(&run);
    assert!(p95 <= P95_FAIL, "cycle p95 {p95:?}");
}
