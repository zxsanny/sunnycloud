//! AZ-3815 decision D3 in the scheduler: each loop runs on a fixed grid (the start, plus its offset by list
//! position, plus whole intervals). Janitors that share an interval never start at the same moment, a late
//! wake-up does not move the later due moments, and a cycle far behind runs once and skips what it missed.

use crate::janitor_support;

use std::sync::Arc;
use std::time::Duration;

use contracts::Janitor;
use janitor_support::{Counting, metrics, start_scheduler, wait_until};
use sc_clock::{ManualClock, Timestamp};
use sunnycloud_server::janitor::{JanitorMetrics, Scheduled, Scheduler};

const START: Timestamp = Timestamp::from_unix_micros(1_794_052_800_000_000);
const INTERVAL: Duration = Duration::from_millis(200);
const STEP: Duration = Duration::from_millis(50);

fn start(clock: &Arc<ManualClock>, janitors: &[Arc<Counting>]) -> Scheduler {
    let registry = metrics();
    let janitor_metrics = Arc::new(JanitorMetrics::new(&registry).expect("janitor families"));
    let jobs = janitors
        .iter()
        .map(|janitor| Scheduled {
            janitor: Arc::clone(janitor) as Arc<dyn Janitor>,
            interval: INTERVAL,
        })
        .collect();
    start_scheduler(clock.clone(), janitor_metrics, jobs).expect("scheduler starts")
}

fn at(elapsed: Duration) -> Timestamp {
    START.checked_add(elapsed).expect("in range")
}

#[tokio::test]
async fn two_janitors_with_the_same_interval_never_start_at_the_same_moment() {
    // Arrange
    let clock = Arc::new(ManualClock::new(START));
    let first = Counting::new("first");
    let second = Counting::new("second");
    let scheduler = start(&clock, &[first.clone(), second.clone()]);

    // Act: the clock in steps that land on every due moment of both grids (offsets 0 and 100 ms).
    for step in 1..=80u32 {
        clock.tick(STEP);
        let elapsed = STEP * step;
        let due = |offset: Duration| {
            elapsed.checked_sub(offset).map_or(0, |since| {
                (since.as_millis() / INTERVAL.as_millis()) as usize
            })
        };
        let (want_first, want_second) = (due(Duration::ZERO), due(INTERVAL / 2));
        wait_until("the cycles due at this step", || {
            first.calls() == want_first && second.calls() == want_second
        })
        .await;
    }
    scheduler.stop().await;

    // Assert
    let expected_first: Vec<_> = (1..=20u32).map(|k| at(INTERVAL * k)).collect();
    let expected_second: Vec<_> = (1..=19u32)
        .map(|k| at(INTERVAL * k + INTERVAL / 2))
        .collect();
    assert_eq!(first.nows(), expected_first);
    assert_eq!(second.nows(), expected_second);
    assert!(
        first.nows().iter().all(|now| !second.nows().contains(now)),
        "the two janitors started together"
    );
}

#[tokio::test]
async fn late_wake_ups_leave_the_due_moments_on_the_grid() {
    // Arrange
    let clock = Arc::new(ManualClock::new(START));
    let counting = Counting::new("counting");
    let scheduler = start(&clock, std::slice::from_ref(&counting));
    let mut position = Duration::ZERO;

    // Act: cycle k is woken 0, 40 or 80 ms after its due moment k × 200 ms; a loop timed from its wake-up would
    // not be due yet at the next on-grid wake-up.
    let mut wakes = Vec::new();
    for k in 1..=50u32 {
        let wake = INTERVAL * k + Duration::from_millis(40) * (k % 3);
        clock.tick(wake - position);
        position = wake;
        wakes.push(at(wake));
        wait_until("the cycle due before this wake-up", || {
            counting.calls() == k as usize
        })
        .await;
    }
    scheduler.stop().await;

    // Assert
    assert_eq!(counting.nows(), wakes);
}

#[tokio::test]
async fn a_loop_far_behind_runs_once_and_skips_the_moments_it_missed() {
    // Arrange
    let clock = Arc::new(ManualClock::new(START));
    let counting = Counting::new("counting");
    let scheduler = start(&clock, std::slice::from_ref(&counting));

    // Act: 3.75 intervals pass at once (due moments 200, 400 and 600 ms missed), then the clock reaches 800 ms.
    clock.tick(INTERVAL * 3 + INTERVAL * 3 / 4);
    wait_until("the one overdue cycle", || counting.calls() == 1).await;
    clock.tick(INTERVAL / 4);
    wait_until("the cycle at the next grid moment", || {
        counting.calls() == 2
    })
    .await;
    scheduler.stop().await;

    // Assert
    assert_eq!(
        counting.nows(),
        [at(INTERVAL * 3 + INTERVAL * 3 / 4), at(INTERVAL * 4)]
    );
}
