//! AZ-3848 AC-2 (PT-08-2, AC-10): an interactive job passes a bulk backlog. A backlog of bulk `stills` jobs, 4 claim
//! loops that each claim once per claim round (a slot that took a job claims again when it is done; the round stands
//! for that job time), and one interactive job enqueued at a fixed cadence through the real `enqueue_in_tx` and
//! `claim`. Each interactive job must be the next claim of the next loop: no bulk claim that starts after the
//! interactive job's enqueue committed may end before that job's own claim starts (with `SKIP LOCKED` the only claim
//! that can pass it over is the one already taking it), and it is claimed within one round.
//!
//! The functional case (any host, 1,000 bulk jobs, a 100 ms round) asserts the ordering, that every interactive job
//! is claimed once and that the backlog outlasts the window, and prints the waits as `NOT-RUN(HW-REF)`. The full
//! scenario (10,000 bulk jobs, the 500 ms round of `worker_claim_poll_interval`, one interactive job every 2 s for
//! 60 s) adds the wait bounds and is ignored by default; on REF-SRV:
//! `cargo test --release -p media-api --test media_perf -- --ignored --nocapture --test-threads=1 perf_priority`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use media_api::Priority;
use media_shared::types::{JobKind, Lane};
use sc_ids::FileHash;
use tokio::sync::Notify;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use crate::perf_support::{host, percentile, report};
use crate::queue_support::{Queue, hash};

/// Interactive jobs use content numbers from here, so their hashes never meet a bulk one.
const INTERACTIVE_BASE: u32 = 1_000_000;
const CLAIM_LOOPS: usize = 4;
const BOUND: Duration = Duration::from_secs(30);

struct Scale {
    bulk: u32,
    round: Duration,
    every: Duration,
    interactive: u32,
}

const CI: Scale = Scale {
    bulk: 1_000,
    round: Duration::from_millis(100),
    every: Duration::from_millis(250),
    interactive: 12,
};

/// 10,000 bulk jobs; one interactive job every 2 s for 60 s; the product's 500 ms claim round.
const REF_SRV: Scale = Scale {
    bulk: 10_000,
    round: Duration::from_millis(500),
    every: Duration::from_secs(2),
    interactive: 30,
};

/// One claim as a loop saw it.
struct Claim {
    started: Instant,
    finished: Instant,
    job: Uuid,
    content: FileHash,
}

struct Interactive {
    content: FileHash,
    committed: Instant,
}

struct Run {
    claims: Vec<Claim>,
    interactive: Vec<Interactive>,
    errors: Vec<String>,
    bulk: u32,
}

/// What PT-08-2 measures for one interactive job: its wait from the committed enqueue to the end of its claim, the
/// bulk claims that passed it over (started after its enqueue, ended before its claim started) and, as an upper
/// bound for the record, the bulk claims that ended between its enqueue and its claim.
struct Measured {
    wait: Duration,
    overtakes: usize,
    ended_between: usize,
}

struct Shared {
    stop: AtomicBool,
    interactive: HashSet<FileHash>,
    interactive_claimed: AtomicUsize,
    claimed: Notify,
}

async fn claim_loop(
    q: Arc<Queue>,
    shared: Arc<Shared>,
    index: usize,
    round: Duration,
) -> (Vec<Claim>, Vec<String>) {
    let offset = round.mul_f64(index as f64 / CLAIM_LOOPS as f64);
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + offset, round);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let worker = format!("w{index}");
    let (mut claims, mut errors) = (Vec::new(), Vec::new());
    while !shared.stop.load(Ordering::SeqCst) {
        tick.tick().await;
        let started = Instant::now();
        let answer = q.queue.claim(Lane::Image, &worker).await;
        let finished = Instant::now();
        match answer {
            Ok(Some(job)) => {
                if shared.interactive.contains(&job.content_hash) {
                    shared.interactive_claimed.fetch_add(1, Ordering::SeqCst);
                    shared.claimed.notify_one();
                }
                claims.push(Claim {
                    started,
                    finished,
                    job: job.job_id,
                    content: job.content_hash,
                });
            }
            Ok(None) => {}
            Err(error) => errors.push(error.to_string()),
        }
    }
    (claims, errors)
}

async fn run(scale: &Scale) -> (Run, Arc<Queue>) {
    let q = Arc::new(Queue::new().await);
    q.add_many(JobKind::Stills, 0, scale.bulk, Priority::Bulk)
        .await;
    let contents: Vec<FileHash> = (0..scale.interactive)
        .map(|k| hash(INTERACTIVE_BASE + k))
        .collect();
    let shared = Arc::new(Shared {
        stop: AtomicBool::new(false),
        interactive: contents.iter().copied().collect(),
        interactive_claimed: AtomicUsize::new(0),
        claimed: Notify::new(),
    });
    let loops: Vec<_> = (0..CLAIM_LOOPS)
        .map(|index| tokio::spawn(claim_loop(q.clone(), shared.clone(), index, scale.round)))
        .collect();

    let mut interactive = Vec::with_capacity(contents.len());
    let mut cadence = tokio::time::interval(scale.every);
    cadence.set_missed_tick_behavior(MissedTickBehavior::Delay);
    for k in 0..scale.interactive {
        cadence.tick().await;
        let spec = q.spec(JobKind::Stills, INTERACTIVE_BASE + k);
        q.enqueue(spec, Priority::Interactive).await;
        interactive.push(Interactive {
            content: spec.content_hash,
            committed: Instant::now(),
        });
    }
    let all = contents.len();
    tokio::time::timeout(BOUND, async {
        while shared.interactive_claimed.load(Ordering::SeqCst) < all {
            shared.claimed.notified().await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "only {} of {all} interactive jobs claimed within {BOUND:?}",
            shared.interactive_claimed.load(Ordering::SeqCst)
        )
    });
    shared.stop.store(true, Ordering::SeqCst);
    let (mut claims, mut errors) = (Vec::new(), Vec::new());
    for handle in loops {
        let (seen, failed) = handle.await.expect("a claim loop ran");
        claims.extend(seen);
        errors.extend(failed);
    }
    let finished = Run {
        claims,
        interactive,
        errors,
        bulk: scale.bulk,
    };
    (finished, q)
}

fn measure(run: &Run) -> Vec<Measured> {
    let by_content: HashMap<FileHash, &Claim> = run
        .claims
        .iter()
        .map(|claim| (claim.content, claim))
        .collect();
    let bulk: Vec<&Claim> = run
        .claims
        .iter()
        .filter(|claim| !run.interactive.iter().any(|i| i.content == claim.content))
        .collect();
    run.interactive
        .iter()
        .map(|job| {
            let own = by_content
                .get(&job.content)
                .expect("every interactive job is claimed");
            Measured {
                wait: own.finished.saturating_duration_since(job.committed),
                overtakes: bulk
                    .iter()
                    .filter(|b| b.started > job.committed && b.finished < own.started)
                    .count(),
                ended_between: bulk
                    .iter()
                    .filter(|b| b.finished > job.committed && b.finished < own.started)
                    .count(),
            }
        })
        .collect()
}

/// Prints the PT-08-2 line and asserts what holds on any host; returns the waits.
fn print_and_check(label: &str, scale: &Scale, run: &Run) -> Vec<Duration> {
    let measured = measure(run);
    let mut waits: Vec<Duration> = measured.iter().map(|m| m.wait).collect();
    let max_wait = waits.iter().copied().max().expect("interactive jobs");
    let p95 = percentile(&mut waits, 95);
    let overtakes: usize = measured.iter().map(|m| m.overtakes).sum();
    let ended_between: usize = measured.iter().map(|m| m.ended_between).sum();
    let bulk_claimed = run.claims.len() - run.interactive.len();
    println!(
        "PT-08-2 {label} on {}: {} bulk jobs, {CLAIM_LOOPS} loops, round {:?}, {} interactive jobs every {:?}: wait \
         p95 {p95:?}, max {max_wait:?}; {overtakes} bulk claims passed an interactive job over; {ended_between} bulk \
         claims ended between an enqueue and its claim; {bulk_claimed} bulk jobs claimed; {} errors",
        host(),
        run.bulk,
        scale.round,
        run.interactive.len(),
        scale.every,
        run.errors.len()
    );
    assert_eq!(run.errors, Vec::<String>::new(), "error rate 0%");
    let distinct: HashSet<Uuid> = run.claims.iter().map(|claim| claim.job).collect();
    assert_eq!(distinct.len(), run.claims.len(), "a job was claimed twice");
    assert_eq!(
        overtakes, 0,
        "a bulk job was claimed before an interactive job enqueued earlier"
    );
    assert!(
        bulk_claimed < usize::try_from(run.bulk).expect("a count"),
        "the bulk backlog drained before the last interactive job, so the window proves nothing"
    );
    waits
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pt_08_2_functional_each_interactive_job_is_the_next_claim_while_a_bulk_backlog_drains() {
    // Arrange
    let scale = &CI;

    // Act
    let (run, q) = run(scale).await;

    // Assert
    print_and_check("functional (timing NOT-RUN(HW-REF))", scale, &run);
    let queue = Arc::into_inner(q).expect("the loops are done");
    let left: i64 = queue
        .count("SELECT count(*) FROM jobs WHERE status = 'queued' AND priority = 1")
        .await;
    assert!(left > 0, "bulk jobs are still queued");
    queue.finish().await;
}

/// PT-08-2 on REF-SRV only: each interactive job claimed within one claim round (500 ms; fail above 2 s).
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "NOT-RUN(HW-REF): PT-08-2 interactive claim wait under a 10,000-job backlog is measured on REF-SRV only"]
async fn pt_08_2_each_interactive_job_is_claimed_within_one_round_under_a_10000_job_backlog() {
    // Arrange
    let scale = &REF_SRV;

    // Act
    let (run, q) = run(scale).await;

    // Assert
    let waits = print_and_check("REF-SRV", scale, &run);
    let max_wait = waits.iter().copied().max().expect("interactive jobs");
    report(
        "PT-08-2",
        "interactive wait (max)",
        max_wait,
        scale.round,
        Duration::from_secs(2),
    );
    assert!(
        max_wait <= Duration::from_secs(2),
        "fail above 2 s: {max_wait:?}"
    );
    assert!(max_wait <= scale.round, "target one round: {max_wait:?}");
    Arc::into_inner(q)
        .expect("the loops are done")
        .finish()
        .await;
}
