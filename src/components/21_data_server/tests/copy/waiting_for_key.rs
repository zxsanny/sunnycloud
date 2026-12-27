//! AC-6: a file under a key id the data server's ring lacks waits for that key without being fetched, is never a
//! failure, and is copied in the first step after the key arrives.

use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn a_file_under_a_missing_key_waits_without_fetching_and_is_copied_once_the_key_arrives() {
    // Arrange
    let mut env = Env::new().await;
    let ds = env.data_server("ds").await;
    let under_key_one = env.committed(&data(40, 30_000)).await;
    // While the data server is off the admin makes key 2 current; new files are wrapped with it.
    env.rotate_main_key().await;
    let under_key_two = env.committed(&data(41, 30_000)).await;
    let engine = env.engine(&ds, settings());

    // Act
    let first = engine.copy_step(10).await.expect("first step");
    let second = engine.copy_step(10).await.expect("second step");
    let fetched_while_waiting = ds.link.fetched_ids();
    env.deliver_keys(&ds).await;
    let after_key = engine.copy_step(10).await.expect("after the key");

    // Assert
    assert_eq!(
        (first.verified, first.rejected, first.waiting_for_key),
        (1, 0, 1)
    );
    assert_eq!(
        (second.verified, second.rejected, second.waiting_for_key),
        (0, 0, 1)
    );
    assert!(
        !fetched_while_waiting.contains(&under_key_two),
        "not fetched while its key is missing"
    );
    assert_eq!((after_key.verified, after_key.waiting_for_key), (1, 0));
    assert!(ds.holds(&env, under_key_one).await);
    assert!(ds.holds(&env, under_key_two).await);
    drop((engine, ds));
    env.finish().await;
}
