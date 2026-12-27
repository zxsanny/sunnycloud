//! AZ-4520 AC-1, AC-4: the tally counts what each data server still misses, by its own held set, over passes of
//! several steps; files under a key it does not hold count as waiting for key, never as missing.

use contracts::StoredBlobs;
use sc_clock::Clock;
use sunnycloud_data_server::{CopyEngine, CopySettings, CopyTally};
use uuid::Uuid;

use crate::copy::support::{DataServer, Env, data, settings};

/// Runs tally steps until a pass finishes.
async fn finished_pass(engine: &CopyEngine) -> (CopyTally, u32) {
    for steps in 1..=20 {
        if let Some(tally) = engine.tally_step().await.expect("tally step") {
            return (tally, steps);
        }
    }
    panic!("no pass finished in 20 steps");
}

/// The files of `ids` this data server lacks, and their stored bytes on the main server.
async fn expected_missing(env: &Env, ds: &DataServer, ids: &[Uuid]) -> (u64, u64) {
    let (mut files, mut bytes) = (0, 0);
    for id in ids {
        if !ds.holds(env, *id).await {
            files += 1;
            bytes += env
                .main
                .stored
                .stored_len(*id)
                .await
                .expect("main holds it");
        }
    }
    (files, bytes)
}

#[tokio::test]
async fn each_data_server_counts_what_it_still_misses_by_its_own_held_set() {
    // Arrange
    let mut env = Env::new().await;
    let (one, two) = (env.data_server("one").await, env.data_server("two").await);
    let mut files = Vec::new();
    for seed in 0..5 {
        files.push(
            env.committed(&data(70 + seed, 10_000 + 3_000 * seed as usize))
                .await,
        );
    }
    env.rotate_main_key().await;
    let under_new_key = env.committed(&data(80, 8_000)).await;
    let small_steps = CopySettings {
        scan_budget: 2,
        ..settings()
    };
    env.engine(&one, settings())
        .copy_step(1)
        .await
        .expect("one copies a file");
    env.engine(&two, settings())
        .copy_step(4)
        .await
        .expect("two copies four");
    let (engine_one, engine_two) = (env.engine(&one, small_steps), env.engine(&two, small_steps));
    let started = env.clock.now_utc();

    // Act
    let (tally_one, steps) = finished_pass(&engine_one).await;
    let (tally_two, _) = finished_pass(&engine_two).await;

    // Assert
    assert!(
        steps >= 3,
        "a pass of six files at two a step takes three steps, took {steps}"
    );
    for (tally, ds) in [(tally_one, &one), (tally_two, &two)] {
        let (missing, bytes) = expected_missing(&env, ds, &files).await;
        assert_eq!((tally.files_missing, tally.bytes_missing), (missing, bytes));
        assert_eq!(tally.waiting_for_key, 1, "the file under the new key waits");
        assert!(!ds.holds(&env, under_new_key).await);
        assert_eq!(tally.as_of, Some(started));
    }
    assert_eq!(tally_one.files_missing, 4);
    assert_eq!(tally_two.files_missing, 1);
    assert!(tally_one.oldest_missing.is_some());
    drop((engine_one, engine_two, one, two));
    env.finish().await;
}

#[tokio::test]
async fn a_complete_copy_counts_nothing_missing_and_the_key_arriving_clears_waiting() {
    // Arrange
    let mut env = Env::new().await;
    let ds = env.data_server("ds").await;
    env.committed(&data(90, 12_000)).await;
    env.rotate_main_key().await;
    env.committed(&data(91, 12_000)).await;
    let engine = env.engine(&ds, settings());
    engine.copy_step(10).await.expect("copy");

    // Act
    let (waiting, _) = finished_pass(&engine).await;
    env.deliver_keys(&ds).await;
    engine.copy_step(10).await.expect("copy after the key");
    let (complete, _) = finished_pass(&engine).await;

    // Assert
    assert_eq!((waiting.files_missing, waiting.waiting_for_key), (0, 1));
    assert_eq!(
        (
            complete.files_missing,
            complete.bytes_missing,
            complete.waiting_for_key
        ),
        (0, 0, 0)
    );
    assert_eq!(complete.oldest_missing, None);
    drop((engine, ds));
    env.finish().await;
}
