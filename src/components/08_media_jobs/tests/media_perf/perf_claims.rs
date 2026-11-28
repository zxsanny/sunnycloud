//! AZ-3848 AC-1 (PT-08-1, AC-10): claim throughput with a deep queue. 100,000 queued jobs over two lanes, 50 closed
//! claim loops (half per lane) through the real `JobQueue::claim` on a pool of at most 20 API-role connections,
//! started over a ramp, then measured over a steady window. The targets are proposed (08 sets none) and replaced by
//! the first REF-SRV baseline.
//!
//! The queue stays deep for the whole run: each loop gives the job it claimed back at once through the real
//! `JobQueue::release` (status `queued`, the attempt returned, due now, so behind every seeded job of its priority),
//! and the depth stays at 100,000 less at most one job in flight per loop, however fast the host claims. Seeding
//! the target rate times the window instead would drain on a host faster than the target and turn the rest of the
//! window into empty polls. Only claims that return a job are measured (latency and claims/s); the release is not
//! in the claim latency, but it is a second statement per claim on the same pool, so the claims/s figure is
//! conservative. An empty poll inside the steady window would mean the queue was not deep: it is counted apart and
//! must not happen.
//!
//! The functional case runs on any host with a short window and asserts what does not depend on the hardware: no
//! error, no empty poll in the steady window, no job held by two loops at once, every job back `queued` with no
//! attempt spent, at most 20 connections; it prints its times as `NOT-RUN(HW-REF)`. The full scenario is ignored by
//! default: on REF-SRV, in release,
//! `cargo test --release -p media-api --test media_perf -- --ignored --nocapture --test-threads=1 perf_claims`.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use media_api::{JobMetrics, JobQueue};
use media_shared::types::Lane;
use sc_clock::{ManualClock, Timestamp};
use sc_db::{Db, DbRole};
use sc_observability::{BuildInfo, Metrics};
use sqlx::Connection;
use uuid::Uuid;

use crate::perf_support::{
    ConnectionPeak, cpu_share, host, percentile, postgres_cpu, report, report_rate,
};
use crate::plans_support::{JOBS, seed_queue};
use crate::queue_support::config;
use crate::support::{Fixture, START};

/// The resource limit of PT-08-1: the claims run on at most this many database connections.
const POOL: u32 = 20;
/// The seeded due times run from 2026-11-05 12:00:00Z for a day; the queue's clock stands after them.
const AFTER_SEEDED_DAY: i64 = START.as_unix_micros() + 86_400_000_000;

struct Scale {
    loops: usize,
    ramp: Duration,
    steady: Duration,
}

/// Short, so that the closed loops load the shared database server of a CI run for less than two seconds.
const CI: Scale = Scale {
    loops: 50,
    ramp: Duration::from_millis(500),
    steady: Duration::from_millis(1_500),
};

const REF_SRV: Scale = Scale {
    loops: 50,
    ramp: Duration::from_secs(10),
    steady: Duration::from_secs(180),
};

/// One claimed job as a loop held it: from the claim's answer to the start of its release. A job that two loops
/// held at once would show two overlapping holds.
type Hold = (Uuid, Instant, Instant);

/// What one claim loop saw.
#[derive(Default)]
struct LoopReport {
    /// Latencies of the claims that returned a job and started in the steady window.
    latencies: Vec<Duration>,
    /// Claims that returned a job and started in the steady window.
    claims: u64,
    holds: Vec<Hold>,
    empty_steady: u64,
    empty_total: u64,
    errors: Vec<String>,
}

struct Report {
    latencies: Vec<Duration>,
    claims: u64,
    holds: Vec<Hold>,
    empty_steady: u64,
    empty_total: u64,
    errors: Vec<String>,
    connections: i64,
    /// The share of this host's CPUs the visible `postgres` processes used over the steady window.
    db_cpu: Option<f64>,
}

impl Report {
    /// Claims that returned a job, per second of the steady window.
    fn throughput(&self, steady: Duration) -> f64 {
        self.claims as f64 / steady.as_secs_f64()
    }

    /// Holds of one job that overlap: the job was handed to a second loop before the first gave it back.
    fn overlapping_holds(&mut self) -> usize {
        self.holds.sort_by_key(|(job, from, _)| (*job, *from));
        self.holds
            .windows(2)
            .filter(|pair| pair[0].0 == pair[1].0 && pair[1].1 < pair[0].2)
            .count()
    }
}

/// One closed claim loop on `lane` until `end`: claim, then give the job back; claims that start at or after
/// `steady_from` are measured.
async fn claim_loop(
    queue: Arc<JobQueue>,
    lane: Lane,
    worker: String,
    start: tokio::time::Instant,
    steady_from: Instant,
    end: Instant,
) -> LoopReport {
    tokio::time::sleep_until(start).await;
    let mut seen = LoopReport::default();
    while Instant::now() < end {
        let began = Instant::now();
        let answer = queue.claim(lane, &worker).await;
        let answered = Instant::now();
        let steady = began >= steady_from;
        match answer {
            Ok(Some(job)) => {
                if steady {
                    seen.latencies.push(answered - began);
                    seen.claims += 1;
                }
                let releasing = Instant::now();
                if let Err(error) = queue.release(job.job_id, &worker).await {
                    seen.errors.push(format!("release: {error}"));
                }
                seen.holds.push((job.job_id, answered, releasing));
            }
            Ok(None) => {
                seen.empty_total += 1;
                if steady {
                    seen.empty_steady += 1;
                }
            }
            Err(error) => seen.errors.push(format!("claim: {error}")),
        }
    }
    seen
}

/// The deep queue, the load of `scale` on a pool of [`POOL`], and what it measured; the database is left for checks.
async fn run(scale: &Scale) -> (Report, sc_testdb::TestDb) {
    let seeded = seed_queue().await;
    let Fixture { db, api } = seeded.fixture;
    api.close().await;
    let mut pool = db.config();
    pool.db_pool_max = POOL;
    let claims = Db::connect(&pool, DbRole::Api)
        .await
        .expect("the claim pool");
    let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(
        AFTER_SEEDED_DAY,
    )));
    let registry = Metrics::new(BuildInfo {
        version: "test",
        commit: "test",
        test_clock: true,
    })
    .expect("metrics");
    let metrics = Arc::new(JobMetrics::register(&registry).expect("job metrics"));
    let queue = Arc::new(JobQueue::new(claims.clone(), clock, &config(), metrics));
    let peak = ConnectionPeak::start(&db.name);

    let begin = Instant::now();
    let steady_from = begin + scale.ramp;
    let end = steady_from + scale.steady;
    let mut loops = Vec::with_capacity(scale.loops);
    for index in 0..scale.loops {
        let lane = if index % 2 == 0 {
            Lane::Image
        } else {
            Lane::Video
        };
        let offset = scale.ramp.mul_f64(index as f64 / scale.loops as f64);
        let start = tokio::time::Instant::from_std(begin + offset);
        loops.push(tokio::spawn(claim_loop(
            queue.clone(),
            lane,
            format!("w{index}"),
            start,
            steady_from,
            end,
        )));
    }
    tokio::time::sleep_until(tokio::time::Instant::from_std(steady_from)).await;
    let cpu_before = postgres_cpu();
    let mut report = Report {
        latencies: Vec::new(),
        claims: 0,
        holds: Vec::new(),
        empty_steady: 0,
        empty_total: 0,
        errors: Vec::new(),
        connections: 0,
        db_cpu: None,
    };
    for handle in loops {
        let seen = handle.await.expect("a claim loop ran");
        report.latencies.extend(seen.latencies);
        report.claims += seen.claims;
        report.holds.extend(seen.holds);
        report.empty_steady += seen.empty_steady;
        report.empty_total += seen.empty_total;
        report.errors.extend(seen.errors);
    }
    let wall = steady_from.elapsed();
    report.db_cpu = match (cpu_before, postgres_cpu()) {
        (Some((before, _)), Some((after, _))) => {
            Some(cpu_share(after.saturating_sub(before), wall))
        }
        _ => None,
    };
    report.connections = peak.stop().await;
    drop(queue);
    claims.close().await;
    (report, db)
}

/// Prints the PT-08-1 line and asserts what holds on any host: no error, no empty poll in the steady window, no job
/// held twice at once, every job back `queued` with its attempt returned, at most [`POOL`] connections.
async fn print_and_check(label: &str, scale: &Scale, report: &mut Report, db: &sc_testdb::TestDb) {
    assert!(report.claims > 0, "no claim in the steady window");
    let p95 = percentile(&mut report.latencies, 95);
    let p99 = percentile(&mut report.latencies, 99);
    let overlapping = report.overlapping_holds();
    let distinct: HashSet<Uuid> = report.holds.iter().map(|(job, ..)| *job).collect();
    println!(
        "PT-08-1 {label} on {}: {} loops, {JOBS} queued jobs kept deep by release, ramp {:?}, steady {:?}: {} claims \
         ({:.0}/s), claim p95 {p95:?}, p99 {p99:?}; {} jobs handed out in all ({} distinct), {} empty polls in the \
         steady window ({} in all), {} errors, {} DB connections at most, DB CPU {}",
        host(),
        scale.loops,
        scale.ramp,
        scale.steady,
        report.claims,
        report.throughput(scale.steady),
        report.holds.len(),
        distinct.len(),
        report.empty_steady,
        report.empty_total,
        report.errors.len(),
        report.connections,
        report
            .db_cpu
            .map_or("not visible on this host".to_owned(), |share| format!(
                "{:.1}%",
                share * 100.0
            )),
    );
    assert_eq!(report.errors, Vec::<String>::new(), "error rate 0%");
    assert_eq!(
        report.empty_steady, 0,
        "an empty poll in the steady window: the queue was not deep"
    );
    assert_eq!(overlapping, 0, "a job was held by two loops at once");
    assert!(
        report.connections <= i64::from(POOL),
        "{} connections",
        report.connections
    );
    let mut admin = db.admin().await;
    let (given_back, all): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE status = 'queued' AND attempts = 0 AND leased_by IS NULL), count(*) \
         FROM jobs",
    )
    .fetch_one(&mut admin)
    .await
    .expect("count the queued jobs");
    admin.close().await.expect("close admin connection");
    assert_eq!(
        (given_back, all),
        (JOBS, JOBS),
        "every claimed job is back in the queue with its attempt returned"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pt_08_1_functional_50_claim_loops_on_a_deep_100000_job_queue_have_no_error_no_empty_poll_and_20_connections()
 {
    // Arrange
    let scale = &CI;

    // Act
    let (mut report, db) = run(scale).await;

    // Assert
    print_and_check(
        "functional (timing NOT-RUN(HW-REF))",
        scale,
        &mut report,
        &db,
    )
    .await;
    assert_eq!(db.finish().await, 0, "connections left open");
}

/// PT-08-1 on REF-SRV only: claim p95 at most 5 ms (fail 20 ms), p99 at most 10 ms (fail 50 ms), at least 1,000
/// claims/s (fail below 300), 0% errors, no empty poll, at most 20 connections, database CPU under 50%.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "NOT-RUN(HW-REF): PT-08-1 claim latency, throughput and database CPU are measured on REF-SRV only"]
async fn pt_08_1_claims_on_a_100000_job_queue_meet_the_latency_and_throughput_targets() {
    // Arrange
    let scale = &REF_SRV;

    // Act
    let (mut measured, db) = run(scale).await;

    // Assert
    print_and_check("REF-SRV", scale, &mut measured, &db).await;
    let ms = Duration::from_millis;
    let p95 = percentile(&mut measured.latencies, 95);
    let p99 = percentile(&mut measured.latencies, 99);
    let rate = measured.throughput(scale.steady);
    let db_cpu = measured
        .db_cpu
        .expect("the database's CPU is visible on REF-SRV (PostgreSQL on this host)");
    report("PT-08-1", "claim p95", p95, ms(5), ms(20));
    report("PT-08-1", "claim p99", p99, ms(10), ms(50));
    report_rate("PT-08-1", "throughput", rate, 1_000.0, 300.0);
    println!("PT-08-1 DB CPU {:.1}% (limit under 50%)", db_cpu * 100.0);
    assert!(p95 <= ms(20), "fail above 20 ms: {p95:?}");
    assert!(p99 <= ms(50), "fail above 50 ms: {p99:?}");
    assert!(rate >= 300.0, "fail below 300 claims/s: {rate:.0}");
    assert!(db_cpu < 0.5, "database CPU {:.1}%", db_cpu * 100.0);
    assert!(p95 <= ms(5), "target 5 ms: {p95:?}");
    assert!(p99 <= ms(10), "target 10 ms: {p99:?}");
    assert!(rate >= 1_000.0, "target 1,000 claims/s: {rate:.0}");
    assert_eq!(db.finish().await, 0, "connections left open");
}
