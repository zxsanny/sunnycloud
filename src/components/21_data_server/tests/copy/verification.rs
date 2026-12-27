//! AC-2: a cut transfer continues from the last byte received, also after a restart; wrong bytes are not counted and
//! are fetched again; a file counts only once 04 installed it.

use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn a_cut_transfer_resumes_from_the_last_byte_received_also_after_a_restart() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(7, 300_000)).await;
    ds.link.state().cut_next_after = Some(10_000);
    let engine = env.engine(&ds, settings());

    // Act
    let cut = engine.copy_step(10).await.expect("cut step");
    let staged = ds.staged(blob_id);
    drop(engine);
    ds.link.clear_ranges();
    let restarted = env.engine(&ds, settings());
    let resumed = restarted.copy_step(10).await.expect("resumed step");

    // Assert
    assert_eq!((cut.verified, cut.rejected), (0, 0));
    assert_eq!(staged, 10_000, "the received bytes are kept");
    let first_range = ds.link.state().ranges[0].2;
    assert_eq!(
        first_range.start, 10_000,
        "continues from the last byte received"
    );
    assert_eq!(resumed.verified, 1);
    assert!(ds.holds(&env, blob_id).await);
    assert_eq!(ds.staged(blob_id), 0, "nothing left staged");
    drop((restarted, ds));
    env.finish().await;
}

#[tokio::test]
async fn wrong_bytes_are_not_counted_and_the_file_is_fetched_again() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(8, 100_000)).await;
    ds.link.state().corrupt_next = true;
    let engine = env.engine(&ds, settings());

    // Act
    let corrupt = engine.copy_step(10).await.expect("corrupt step");
    let held_after_corrupt = ds.holds(&env, blob_id).await;
    let staged_after_corrupt = ds.staged(blob_id);
    ds.link.clear_ranges();
    let again = engine.copy_step(10).await.expect("second step");

    // Assert
    assert_eq!((corrupt.verified, corrupt.rejected), (0, 1));
    assert!(
        !held_after_corrupt,
        "a file with wrong bytes does not count as held"
    );
    assert_eq!(staged_after_corrupt, 0, "the wrong bytes are dropped");
    assert_eq!(
        ds.link.state().ranges[0].2.start,
        0,
        "fetched again from the start"
    );
    assert_eq!((again.verified, again.rejected), (1, 0));
    assert!(ds.holds(&env, blob_id).await);
    drop((engine, ds));
    env.finish().await;
}
