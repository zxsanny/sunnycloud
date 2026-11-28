//! PT-07a-1 (AZ-3772 AC-4): hot-row throughput of the ledger. A closed loop of commit-shaped transactions
//! (`reserve`, `release_reservation`, `adjust_used(+size)`, the shape 02 and 03 use), first with every slot on one
//! account, then with one account per slot; each slot has its own pool connection, starts on a linear ramp, and a
//! deadlock is retried once and counted apart. Only transactions that start after the ramp and end inside the window
//! are measured.
//!
//! Two tests, as the other perf suites: a functional one that runs in CI on any host with a small load (8 slots: the
//! CI database allows 100 connections for every test running beside it) and asserts only what does not depend on the
//! hardware (0% errors after the deadlock retry, exact counters at the end, the connection bound), printing its
//! numbers as `NOT-RUN(HW-REF)`; and the full scenario (64 slots on 64 connections, 10 s ramp, 2 minutes per phase)
//! with its thresholds, a release gate valid on REF-SRV (C-REF) only: ignored by default as `NOT-RUN(HW-REF)`, and a
//! run on any other host is informational, never a pass. On REF-SRV, in release, alone:
//! `cargo test --release -p sunnycloud-quota --test perf_hot_row -- --ignored --nocapture --test-threads=1`.
//! Each phase prints one `PT-07a-1` line with its numbers and the host's hardware; the REF-SRV case then prints one
//! line per metric marked `PASS`, `TARGET-MISSED` or `FAIL` before it asserts. The database host's CPU (under 60% on
//! REF-SRV) is not sampled here: the perf runner's host sampler records it next to these lines.

mod support;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use contracts::QuotaLedger;
use sc_db::{Db, Scope};
use sqlx::Connection;
use support::{Harness, TIB, account_with_quota, ledger, quota_row};
use tokio::time::sleep_until;
use uuid::Uuid;

const SIZE: i64 = 4096;
const LIMIT: i64 = TIB;
const API_SESSIONS: &str = "SELECT count(*) FROM pg_stat_activity \
     WHERE datname = current_database() AND backend_type = 'client backend' AND usename = $1";

#[derive(Debug, Clone, Copy)]
struct Shape {
    slots: usize,
    ramp: Duration,
    window: Duration,
}

const FUNCTIONAL: Shape = Shape {
    slots: 8,
    ramp: Duration::from_secs(1),
    window: Duration::from_secs(3),
};

const REF_SRV: Shape = Shape {
    slots: 64,
    ramp: Duration::from_secs(10),
    window: Duration::from_secs(120),
};

/// One phase as the harness saw it.
#[derive(Debug, Default)]
struct Phase {
    /// Times of the transactions that started after the ramp and ended inside the window.
    measured: Vec<Duration>,
    /// Every transaction that committed, by account, in bytes: the row must say the same.
    committed: HashMap<Uuid, i64>,
    attempted: usize,
    retried: usize,
    errors: Vec<String>,
    /// Client sessions of the API role at the end of the window, above those open before the pool connected.
    connections: i64,
    window: Duration,
}

impl Phase {
    fn rate(&self) -> f64 {
        self.measured.len() as f64 / self.window.as_secs_f64()
    }

    fn p95(&self) -> Duration {
        let mut times = self.measured.clone();
        assert!(!times.is_empty(), "no transaction was measured");
        times.sort_unstable();
        times[(times.len() * 95 / 100).min(times.len() - 1)]
    }
}

/// One slot's outcome: its account, what it committed, the measured times, and its counts.
struct Slot {
    account: Uuid,
    committed: i64,
    measured: Vec<Duration>,
    attempted: usize,
    retried: usize,
    errors: Vec<String>,
}

async fn commit_shaped(db: &Db, account: Uuid) -> Result<(), String> {
    db.run(Scope::Account(account), async |tx| {
        let ledger = ledger(LIMIT);
        ledger.reserve(tx, account, SIZE).await?;
        ledger.release_reservation(tx, account, SIZE).await?;
        ledger.adjust_used(tx, account, SIZE).await
    })
    .await
    .map_err(|error| format!("{error:?}"))
}

/// The transaction, retried once on a deadlock (40P01) as 02 does; whether it was retried.
async fn execute(db: &Db, account: Uuid) -> (Result<(), String>, bool) {
    match commit_shaped(db, account).await {
        Err(error) if error.contains("40P01") => (commit_shaped(db, account).await, true),
        other => (other, false),
    }
}

async fn slot_loop(
    db: Db,
    account: Uuid,
    start: Instant,
    measure_from: Instant,
    end: Instant,
) -> Slot {
    let mut slot = Slot {
        account,
        committed: 0,
        measured: Vec::new(),
        attempted: 0,
        retried: 0,
        errors: Vec::new(),
    };
    // The ramp: this slot's start time on the load profile, not a wait for a state.
    sleep_until(start.into()).await;
    while Instant::now() < end {
        let began = Instant::now();
        let (result, retried) = execute(&db, account).await;
        let ended = Instant::now();
        slot.attempted += 1;
        slot.retried += usize::from(retried);
        match result {
            Ok(()) => {
                slot.committed += SIZE;
                if began >= measure_from && ended <= end {
                    slot.measured.push(ended - began);
                }
            }
            Err(error) => slot.errors.push(error),
        }
    }
    slot
}

/// Runs one phase: `accounts` holds one account (every slot on it) or one per slot.
async fn run_phase(harness: &Harness, shape: Shape, accounts: &[Uuid]) -> Phase {
    let baseline = api_sessions(harness).await;
    let db = harness
        .api_with_pool(u32::try_from(shape.slots).expect("slots fit"))
        .await;
    let t0 = Instant::now();
    let (measure_from, end) = (t0 + shape.ramp, t0 + shape.ramp + shape.window);
    let slots: Vec<_> = (0..shape.slots)
        .map(|index| {
            let account = accounts[index % accounts.len()];
            let start = t0 + shape.ramp.mul_f64(index as f64 / shape.slots as f64);
            tokio::spawn(slot_loop(db.clone(), account, start, measure_from, end))
        })
        .collect();
    let mut phase = Phase {
        window: shape.window,
        ..Phase::default()
    };
    for slot in slots {
        let slot = slot.await.expect("slot task");
        *phase.committed.entry(slot.account).or_default() += slot.committed;
        phase.measured.extend(slot.measured);
        phase.attempted += slot.attempted;
        phase.retried += slot.retried;
        phase.errors.extend(slot.errors);
    }
    phase.connections = api_sessions(harness).await - baseline;
    drop(db);
    phase
}

/// Client sessions of the API role on the test database. Not `TestDb::open_connections`: that counts every backend
/// on the database, and the hot row's updates bring an autovacuum worker to it during the run.
async fn api_sessions(harness: &Harness) -> i64 {
    let mut admin = harness.db.admin().await;
    let count = sqlx::query_scalar(API_SESSIONS)
        .bind(support::API)
        .fetch_one(&mut admin)
        .await
        .expect("count API sessions");
    admin.close().await.expect("close admin connection");
    count
}

async fn accounts(harness: &Harness, count: usize) -> Vec<Uuid> {
    let mut conn = harness.fixture_conn().await;
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        let id = Uuid::new_v4();
        account_with_quota(&mut conn, id, Some(LIMIT), 0, 0).await;
        ids.push(id);
    }
    conn.close().await.expect("close fixture connection");
    ids
}

/// Both phases on a fresh database: (hot account, one account per slot).
async fn run(shape: Shape) -> (Harness, Phase, Phase) {
    let harness = Harness::new().await;
    let hot = accounts(&harness, 1).await;
    let hot_phase = run_phase(&harness, shape, &hot).await;
    let spread = accounts(&harness, shape.slots).await;
    let spread_phase = run_phase(&harness, shape, &spread).await;
    (harness, hot_phase, spread_phase)
}

/// The host the numbers were taken on, with CPU model, logical CPUs and memory (environment.md, REF-SRV).
fn host() -> String {
    let read = |path: &str| {
        std::fs::read_to_string(path).unwrap_or_else(|error| format!("unknown ({error})"))
    };
    let field = |info: &str, key: &str| {
        info.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                (name.trim() == key).then(|| value.trim().to_owned())
            })
            .unwrap_or_else(|| "unknown".to_owned())
    };
    let cpu = read("/proc/cpuinfo");
    let logical = cpu
        .lines()
        .filter(|line| line.starts_with("processor"))
        .count();
    format!(
        "{} ({}, {logical} logical CPUs, memory {})",
        read("/proc/sys/kernel/hostname").trim(),
        field(&cpu, "model name"),
        field(&read("/proc/meminfo"), "MemTotal")
    )
}

fn print_phase(label: &str, name: &str, shape: Shape, phase: &Phase) {
    println!(
        "PT-07a-1 {label} {name} on {}: {} slots, {} tx measured in {:?} = {:.0} tx/s, p95 {:?}, {} attempted, \
         {} errors, {} retried deadlocks, {} pool connections",
        host(),
        shape.slots,
        phase.measured.len(),
        phase.window,
        phase.rate(),
        phase.p95(),
        phase.attempted,
        phase.errors.len(),
        phase.retried,
        phase.connections
    );
}

/// The hardware-independent half: no error after the deadlock retry, every row exactly what the harness committed
/// with nothing left reserved, and no more new server sessions than the pool's size.
async fn assert_functional(harness: &Harness, shape: Shape, phase: &Phase) {
    assert!(
        phase.errors.is_empty(),
        "{:?}",
        &phase.errors[..phase.errors.len().min(5)]
    );
    assert!(!phase.measured.is_empty(), "nothing measured: {phase:?}");
    let mut conn = harness.fixture_conn().await;
    for (account, committed) in &phase.committed {
        assert_eq!(
            quota_row(&mut conn, *account).await,
            (Some(LIMIT), *committed, 0)
        );
    }
    conn.close().await.expect("close fixture connection");
    let bound = i64::try_from(shape.slots).expect("slots fit");
    assert!(
        phase.connections <= bound,
        "{} connections, bound {bound}",
        phase.connections
    );
}

/// `PASS` at or better than the target, `TARGET-MISSED` up to the failure threshold, `FAIL` beyond it.
fn verdict(
    better_or_equal: impl Fn(f64, f64) -> bool,
    value: f64,
    target: f64,
    fail: f64,
) -> &'static str {
    if better_or_equal(value, target) {
        "PASS"
    } else if better_or_equal(value, fail) {
        "TARGET-MISSED"
    } else {
        "FAIL"
    }
}

fn report(metric: &str, value: f64, target: f64, fail: f64, at_most: bool) {
    let better: fn(f64, f64) -> bool = if at_most {
        |v, t| v <= t
    } else {
        |v, t| v >= t
    };
    println!(
        "PT-07a-1 {metric} {value:.2}: {} (target {target}, fail {} {fail})",
        verdict(better, value, target, fail),
        if at_most { "above" } else { "below" }
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pt_07a_1_functional_hot_row_loop_has_no_errors_and_exact_counters() {
    // Arrange
    let shape = FUNCTIONAL;

    // Act
    let (harness, hot, spread) = run(shape).await;

    // Assert
    print_phase(
        "functional (timing NOT-RUN(HW-REF))",
        "one hot account",
        shape,
        &hot,
    );
    print_phase(
        "functional (timing NOT-RUN(HW-REF))",
        "one account per slot",
        shape,
        &spread,
    );
    assert_eq!(hot.committed.len(), 1);
    assert_eq!(spread.committed.len(), shape.slots);
    assert_functional(&harness, shape, &hot).await;
    assert_functional(&harness, shape, &spread).await;
    harness.finish().await;
}

/// PT-07a-1 on REF-SRV only: 64 slots on one account, then 64 accounts with one each, each phase 2 minutes after a
/// 10 s ramp. Hot-account p95 at most 30 ms (fail 100 ms) and at least 500 tx/s (fail 200 tx/s); 64-account p95 at
/// most 5 ms (fail 20 ms); 0% errors excluding retried deadlocks.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "NOT-RUN(HW-REF): PT-07a-1 hot-row latency and throughput are measured on REF-SRV only"]
async fn pt_07a_1_hot_row_latency_and_throughput_meet_the_targets() {
    // Arrange
    let shape = REF_SRV;

    // Act
    let (harness, hot, spread) = run(shape).await;

    // Assert
    print_phase("REF-SRV", "one hot account", shape, &hot);
    print_phase("REF-SRV", "one account per slot", shape, &spread);
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    report("hot-account p95 ms", ms(hot.p95()), 30.0, 100.0, true);
    report("64-account p95 ms", ms(spread.p95()), 5.0, 20.0, true);
    report(
        "hot-account throughput tx/s",
        hot.rate(),
        500.0,
        200.0,
        false,
    );
    assert_functional(&harness, shape, &hot).await;
    assert_functional(&harness, shape, &spread).await;
    assert!(
        hot.p95() <= Duration::from_millis(100),
        "fail above 100 ms: {:?}",
        hot.p95()
    );
    assert!(
        spread.p95() <= Duration::from_millis(20),
        "fail above 20 ms: {:?}",
        spread.p95()
    );
    assert!(
        hot.rate() >= 200.0,
        "fail below 200 tx/s: {:.0}",
        hot.rate()
    );
    // The targets (30 ms, 5 ms, 500 tx/s) are reported above as TARGET-MISSED, not gated: only the failure
    // thresholds fail the run, as in the other PT cases (scheduler_overhead.rs, the consumer perf cases).
    harness.finish().await;
}
