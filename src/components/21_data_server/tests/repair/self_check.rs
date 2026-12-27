//! AC-2: a copy damaged on a data server is found by its self-check and fetched again from a listed holder (today the
//! main server); it counts again only after 04 installed a passing copy. A lost copy is fetched again by the copy
//! step. The self-check is paced by its bytes budget.

use std::fs;

use sunnycloud_data_server::CopySettings;

use crate::repair::copy_support::{Env, data, settings};
use crate::repair::support::{copy_all, copy_file, engine, flip, on_disk, self_check};

#[tokio::test]
async fn a_flipped_bit_in_a_copy_is_found_and_the_copy_is_fetched_again_from_the_main_server() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let sound = env.committed(&data(10, 50_000)).await;
    let damaged = env.committed(&data(11, 150_000)).await;
    copy_all(&env, &ds).await;
    flip(&copy_file(&ds, damaged));
    ds.link.clear_ranges();
    let engine = engine(&env, &ds);

    // Act
    let first = self_check(&engine).await;
    let fetched = ds.link.fetched_ids();
    let second = self_check(&engine).await;

    // Assert
    assert_eq!(
        (
            first.checked,
            first.damaged,
            first.refetched,
            first.waiting_for_key
        ),
        (2, 1, 1, 0)
    );
    assert_eq!(
        fetched,
        vec![damaged],
        "only the damaged copy is fetched again"
    );
    assert!(ds.holds(&env, damaged).await && ds.holds(&env, sound).await);
    assert_eq!((second.checked, second.damaged), (2, 0));
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_damaged_copy_counts_again_only_after_a_fetched_copy_passed_verification() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(12, 100_000)).await;
    copy_all(&env, &ds).await;
    flip(&copy_file(&ds, blob_id));
    let damaged_bytes = on_disk(&copy_file(&ds, blob_id));
    ds.link.state().corrupt_next = true;
    let engine = engine(&env, &ds);

    // Act
    let wrong_bytes = self_check(&engine).await;
    let after_wrong = on_disk(&copy_file(&ds, blob_id));
    let again = self_check(&engine).await;

    // Assert
    assert_eq!((wrong_bytes.damaged, wrong_bytes.refetched), (1, 0));
    assert_eq!(
        after_wrong, damaged_bytes,
        "wrong fetched bytes never replace the copy"
    );
    assert_eq!((again.damaged, again.refetched), (1, 1));
    assert!(ds.holds(&env, blob_id).await);
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_lost_copy_is_not_checked_and_the_copy_step_fetches_it_again() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(13, 60_000)).await;
    copy_all(&env, &ds).await;
    fs::remove_file(copy_file(&ds, blob_id)).expect("copy removed");
    let engine = engine(&env, &ds);

    // Act
    let checked = self_check(&engine).await;
    let copied = engine.copy_step(10).await.expect("copy step");

    // Assert
    assert_eq!((checked.checked, checked.damaged), (0, 0));
    assert_eq!(copied.verified, 1);
    assert!(ds.holds(&env, blob_id).await);
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_self_check_step_reads_no_more_than_its_bytes_budget_and_the_next_one_continues() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    env.committed(&data(14, 40_000)).await;
    env.committed(&data(15, 40_000)).await;
    copy_all(&env, &ds).await;
    let engine = env.engine(
        &ds,
        CopySettings {
            check_budget: 1,
            ..settings()
        },
    );

    // Act
    let first = self_check(&engine).await;
    let second = self_check(&engine).await;
    let third = self_check(&engine).await;

    // Assert
    assert_eq!((first.checked, second.checked, third.checked), (1, 1, 1));
    drop((engine, ds));
    env.finish().await;
}
