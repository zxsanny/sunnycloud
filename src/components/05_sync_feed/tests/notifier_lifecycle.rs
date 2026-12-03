//! AC-9 (IT-05-15): a notify wakes exactly the waiters of its account, and its wall-clock budget. This binary holds
//! these tests only, so the timing is not disturbed by other suites in the process.

use std::time::{Duration, Instant};

use contracts::FeedNotifier;
use sunnycloud_sync_feed::InProcessNotifier;
use uuid::Uuid;

const NOTIFIES: u128 = 100_000;
const TIME_BUDGET: Duration = Duration::from_millis(200);

fn notify_distinct_accounts(notifier: &InProcessNotifier) {
    for index in 0..NOTIFIES {
        notifier.notify(Uuid::from_u128(index + 1), 1);
    }
}

#[tokio::test]
async fn with_waiters_a_notify_wakes_exactly_that_accounts_waiters() {
    // Arrange
    let notifier = InProcessNotifier::new();
    let (target, bystander) = (Uuid::from_u128(1), Uuid::from_u128(u128::MAX));
    let mut waiting = [notifier.subscribe(target), notifier.subscribe(target)];
    let mut other = notifier.subscribe(bystander);

    // Act
    notify_distinct_accounts(&notifier);
    let woken = waiting
        .each_mut()
        .map(|subscription| subscription.notified());
    for wake in woken {
        wake.await;
    }

    // Assert
    assert!(
        tokio::time::timeout(Duration::ZERO, other.notified())
            .await
            .is_err(),
        "an account outside the notified range stays parked"
    );
    assert_eq!(notifier.waiting_accounts(), 2);
    drop((waiting, other));
    assert_eq!(notifier.waiting_accounts(), 0);
}

/// The 200 ms budget of AC-9 is a wall-clock bound; it is measured alone on a quiet host.
#[test]
#[ignore = "wall-clock budget: run alone, `cargo test -- --ignored`, on a host with no other load"]
fn a_hundred_thousand_notifies_without_waiters_take_under_two_hundred_milliseconds() {
    // Arrange
    let notifier = InProcessNotifier::new();

    // Act
    let started = Instant::now();
    notify_distinct_accounts(&notifier);
    let elapsed = started.elapsed();

    // Assert
    assert!(elapsed < TIME_BUDGET, "took {elapsed:?}");
}
