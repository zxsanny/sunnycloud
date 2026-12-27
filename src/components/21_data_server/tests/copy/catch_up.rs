//! AC-1: after a day off, and after a restart, only the files the data server does not hold are transferred.

use contracts::GcReason;

use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn after_a_day_off_and_a_restart_only_missing_files_are_transferred() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let first = [
        env.committed(&data(1, 150_000)).await,
        env.committed(&data(2, 20_000)).await,
        env.committed(&data(3, 90_000)).await,
    ];
    let engine = env.engine(&ds, settings());
    let before_off = engine.copy_step(100).await.expect("first copy");
    drop(engine);
    ds.link.clear_ranges();
    // While the data server is off: two uploads, a replacement (the old file retained) and a deletion.
    let uploads = [
        env.committed(&data(4, 70_000)).await,
        env.committed(&data(5, 5_000)).await,
    ];
    let replacement = env.committed(&data(6, 80_000)).await;
    env.queue(first[0], GcReason::Replaced).await;
    env.queue(first[1], GcReason::Deleted).await;

    // Act
    let restarted = env.engine(&ds, settings());
    let after_restart = restarted.copy_step(100).await.expect("catch-up");
    let fetched = ds.link.fetched_ids();
    ds.link.clear_ranges();
    let again = restarted.copy_step(100).await.expect("nothing left");

    // Assert
    assert_eq!(before_off.verified, 3);
    assert_eq!(after_restart.verified, 3);
    let mut expected = vec![uploads[0], uploads[1], replacement];
    expected.sort();
    let mut fetched_sorted = fetched.clone();
    fetched_sorted.sort();
    assert_eq!(
        fetched_sorted, expected,
        "only the new files were transferred"
    );
    assert_eq!(again.verified, 0);
    assert!(
        ds.link.state().ranges.is_empty(),
        "no held file transferred again"
    );
    for blob_id in first.iter().chain(&uploads).chain([&replacement]) {
        assert!(ds.holds(&env, *blob_id).await, "{blob_id} held");
    }
    drop((restarted, ds));
    env.finish().await;
}
