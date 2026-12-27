//! AC-5: an unreachable main server and one that refuses the credential are reported apart, retried after pauses
//! that grow, and nothing held is removed meanwhile.

use std::time::Duration;

use contracts::{DataServerRunError, Holder};

use crate::copy::link::Down;
use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn an_unreachable_main_server_is_retried_after_growing_pauses_and_nothing_held_is_removed() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let held = env.committed(&data(30, 50_000)).await;
    let engine = env.engine(&ds, settings());
    engine.copy_step(10).await.expect("first copy");
    ds.link.state().main_down = Some(Down::Unreachable);
    let calls = || ds.link.state().wanted_calls;
    let base = calls();

    // Act
    let first = engine.copy_step(10).await;
    let inside_first_pause = engine.copy_step(10).await;
    let calls_inside_first = calls();
    env.clock.tick(Duration::from_secs(10));
    let second = engine.copy_step(10).await;
    env.clock.tick(Duration::from_secs(10));
    let inside_second_pause = engine.copy_step(10).await;
    let calls_inside_second = calls();
    env.clock.tick(Duration::from_secs(10));
    let third = engine.copy_step(10).await;
    ds.link.state().main_down = None;
    let new_file = env.committed(&data(31, 50_000)).await;
    env.clock.tick(Duration::from_secs(40));
    let back = engine.copy_step(10).await.expect("main server back");

    // Assert
    for result in [
        &first,
        &inside_first_pause,
        &second,
        &inside_second_pause,
        &third,
    ] {
        assert!(
            matches!(result, Err(DataServerRunError::MainUnreachable)),
            "{result:?}"
        );
    }
    assert_eq!(
        calls_inside_first,
        base + 1,
        "no call inside the first 10 s pause"
    );
    assert_eq!(calls_inside_second, base + 2, "the second pause is 20 s");
    assert_eq!(calls(), base + 4, "after the third pause of 40 s");
    assert_eq!(back.verified, 1);
    assert!(ds.holds(&env, held).await, "the held copy is kept");
    assert!(ds.holds(&env, new_file).await);
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_refused_credential_is_reported_apart_from_an_unreachable_main_server() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let held = env.committed(&data(32, 50_000)).await;
    let engine = env.engine(&ds, settings());
    engine.copy_step(10).await.expect("first copy");
    let missing = env.committed(&data(33, 50_000)).await;

    // Act
    ds.link.state().main_down = Some(Down::Refused);
    let refused_list = engine.copy_step(10).await;
    let paused = engine.copy_step(10).await;
    env.clock.tick(Duration::from_secs(10));
    {
        let mut link = ds.link.state();
        link.main_down = None;
        link.holder_down = vec![(Holder::Main, Down::Unreachable)];
    }
    let unreachable_bytes = engine.copy_step(10).await;
    env.clock.tick(Duration::from_secs(20));
    ds.link.state().holder_down = vec![(Holder::Main, Down::Refused)];
    let refused_bytes = engine.copy_step(10).await;

    // Assert
    assert!(
        matches!(refused_list, Err(DataServerRunError::Revoked)),
        "{refused_list:?}"
    );
    assert!(
        matches!(paused, Err(DataServerRunError::Revoked)),
        "{paused:?}"
    );
    assert!(
        matches!(unreachable_bytes, Err(DataServerRunError::MainUnreachable)),
        "{unreachable_bytes:?}"
    );
    assert!(
        matches!(refused_bytes, Err(DataServerRunError::Revoked)),
        "{refused_bytes:?}"
    );
    assert!(ds.holds(&env, held).await, "the held copy is kept");
    assert!(!ds.holds(&env, missing).await);
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_holder_failing_unexpectedly_for_every_file_makes_the_step_an_error_and_counts_nothing() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let files = [
        env.committed(&data(34, 20_000)).await,
        env.committed(&data(35, 20_000)).await,
    ];
    let engine = env.engine(&ds, settings());
    ds.link.state().holder_down = vec![(Holder::Main, Down::Broken)];

    // Act
    let broken = engine.copy_step(10).await;
    ds.link.state().holder_down.clear();
    let mended = engine.copy_step(10).await.expect("holder mended");

    // Assert
    assert!(
        matches!(broken, Err(DataServerRunError::Unexpected(_))),
        "{broken:?}"
    );
    assert_eq!(mended.verified, 2);
    for blob_id in files {
        assert!(ds.holds(&env, blob_id).await);
    }
    drop((engine, ds));
    env.finish().await;
}
