//! PT-07a-1 (AZ-3772 AC-4): hot-row throughput of the ledger. A closed loop of commit-shaped transactions
//! (`reserve`, `release_reservation`, `adjust_used(+size)`, the shape 02 and 03 use), first with every slot on one
//! account, then with one account per slot; each slot has its own pool connection, starts on a linear ramp, and a
//! deadlock is retried once and counted apart. Only transactions that start after the ramp and end inside the window
//! are measured.
//!
//! The test runs on any host with a small load (8 slots: the CI database allows 100 connections for every test
//! running beside it) and asserts only what does not depend on the hardware (0% errors after the deadlock retry,
//! exact counters at the end, the connection bound); it prints its numbers without judging them.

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
