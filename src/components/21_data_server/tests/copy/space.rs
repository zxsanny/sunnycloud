//! AC-4: the space limit and the free-space floor stop copying before the next file would cross them; "full" and the
//! number of files waiting are reported, no held copy is dropped, and copying resumes once there is room again.
//! The production gauge reads the real volume through 04.

use sunnycloud_data_server::{CopySettings, SpaceGauge as _, StoredSpace};

use crate::copy::support::{Env, data, settings};

const FILE: usize = 60_000;

#[tokio::test]
async fn the_space_limit_stops_before_the_next_file_and_a_raised_limit_resumes() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let mut files = [
        env.committed(&data(20, FILE)).await,
        env.committed(&data(21, FILE)).await,
        env.committed(&data(22, FILE)).await,
    ];
    files.sort();
    let stored = env.main_bytes(files[0]).await.len() as u64;
    let limited = CopySettings {
        space_limit: Some(ds.gauge.held() + stored + stored / 2),
        ..settings()
    };
    let engine = env.engine(&ds, limited);

    // Act
    let first = engine.copy_step(100).await.expect("first step");
    let second = engine.copy_step(100).await.expect("second step");
    let held_while_full = ds.holds(&env, files[0]).await;
    drop(engine);
    let raised = env.engine(&ds, settings());
    let resumed = raised.copy_step(100).await.expect("raised limit");

    // Assert
    assert_eq!(first.verified, 1);
    assert!(first.stopped_full);
    assert_eq!(first.waiting_for_space, 2);
    assert_eq!(second.verified, 0);
    assert!(second.stopped_full);
    assert_eq!(second.waiting_for_space, 2);
    assert!(held_while_full, "the held copy is kept");
    assert_eq!(resumed.verified, 2);
    assert!(!resumed.stopped_full);
    for blob_id in files {
        assert!(ds.holds(&env, blob_id).await);
    }
    drop((raised, ds));
    env.finish().await;
}

#[tokio::test]
async fn the_limit_set_on_the_main_server_holds_from_the_next_step_and_the_smaller_one_wins() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let files = [
        env.committed(&data(26, FILE)).await,
        env.committed(&data(27, FILE)).await,
    ];
    let stored = env.main_bytes(files[0]).await.len() as u64;
    let set = ds.gauge.held() + stored + stored / 2;
    let (id, own) = (ds.id, 1 << 40);
    env.db
        .admin_exec(&format!(
            "INSERT INTO server_space_limits (data_server_id, limit_bytes) VALUES ('{id}', {set})"
        ))
        .await;
    let engine = env.engine(
        &ds,
        CopySettings {
            space_limit: Some(own),
            ..settings()
        },
    );

    // Act
    let limited = engine.copy_step(100).await.expect("limited step");
    let while_set = engine.space_limit();
    env.db.admin_exec("DELETE FROM server_space_limits").await;
    let resumed = engine.copy_step(100).await.expect("limit removed");

    // Assert
    assert_eq!((limited.verified, limited.stopped_full), (1, true));
    assert_eq!((while_set, engine.space_limit()), (Some(set), Some(own)));
    assert_eq!((resumed.verified, resumed.stopped_full), (1, false));
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn the_free_space_floor_stops_copying_keeps_held_copies_and_resumes_where_it_stopped() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let mut files = [
        env.committed(&data(23, FILE)).await,
        env.committed(&data(24, FILE)).await,
        env.committed(&data(25, FILE)).await,
    ];
    files.sort();
    let stored = env.main_bytes(files[0]).await.len() as u64;
    let floor = 1 << 20;
    let engine = env.engine(
        &ds,
        CopySettings {
            free_floor: floor,
            ..settings()
        },
    );
    // Room for one file: its staged bytes and its installed copy above the floor.
    ds.gauge.set_free(floor + 2 * stored + stored / 2);

    // Act
    let first = engine.copy_step(100).await.expect("first step");
    ds.gauge.set_free(floor);
    let below = engine.copy_step(100).await.expect("at the floor");
    ds.link.clear_ranges();
    ds.gauge.set_free(1 << 40);
    let resumed = engine.copy_step(100).await.expect("room again");
    let next_pass = engine.copy_step(100).await.expect("next pass");

    // Assert
    assert_eq!((first.verified, first.waiting_for_space), (1, 2));
    assert!(first.stopped_full);
    assert_eq!((below.verified, below.waiting_for_space), (0, 2));
    assert!(below.stopped_full);
    assert!(ds.holds(&env, files[0]).await, "nothing held is dropped");
    assert_eq!(resumed.verified, 2);
    assert!(!resumed.stopped_full);
    assert!(
        !ds.link.fetched_ids().contains(&files[0]),
        "the held copy is not fetched again"
    );
    assert_eq!(next_pass.verified, 0);
    for blob_id in files {
        assert!(ds.holds(&env, blob_id).await);
    }
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn the_stored_space_gauge_reports_the_data_server_volumes_held_and_free_bytes() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let files = [
        env.committed(&data(26, FILE)).await,
        env.committed(&data(27, FILE)).await,
    ];
    let engine = env.engine(&ds, settings());
    let copied = engine.copy_step(100).await.expect("copy step");
    let mut expected = 0;
    for blob_id in files {
        expected += env.main_bytes(blob_id).await.len() as u64;
    }
    let gauge = StoredSpace(ds.stored.clone());

    // Act
    let usage = gauge.usage().await.expect("volume usage");

    // Assert
    assert_eq!(copied.verified, 2);
    assert_eq!(usage.held_bytes, expected);
    assert!(usage.free_bytes > 0);
    drop((gauge, engine, ds));
    env.finish().await;
}
