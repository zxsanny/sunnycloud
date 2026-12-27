//! AC-5: damage while every data server is off behaves as today (the main server still lists its files, without the
//! damaged one's holder) and is repaired once a data server is back.

use std::time::Duration;

use contracts::{CopySource as _, DataServerRunError, Holder};

use crate::repair::copy_support::{Env, data};
use crate::repair::link::Down;
use crate::repair::support::{
    copy_all, damage_main, engine, main_file, main_whole, marked, on_disk, repair,
};

#[tokio::test]
async fn damage_found_while_the_data_server_is_off_is_repaired_once_it_is_back() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(40, 80_000)).await;
    copy_all(&env, &ds).await;
    let before = on_disk(&main_file(&env, blob_id));
    let engine = engine(&env, &ds);
    ds.link.state().main_down = Some(Down::Unreachable);
    damage_main(&env, blob_id).await;

    // Act
    let off = engine.repair_step(10).await;
    let listed = env
        .main
        .source
        .wanted(ds.id, None, 10)
        .await
        .expect("listing while damaged");
    ds.link.state().main_down = None;
    let paused = engine.repair_step(10).await;
    env.clock.tick(Duration::from_secs(10));
    let back = repair(&engine).await;

    // Assert
    assert!(matches!(off, Err(DataServerRunError::MainUnreachable)));
    assert!(
        matches!(paused, Err(DataServerRunError::MainUnreachable)),
        "paused, no call"
    );
    let item = listed
        .items
        .iter()
        .find(|item| item.blob_id == blob_id)
        .expect("listed");
    assert!(
        !item.holders.contains(&Holder::Main),
        "the damaged file is not handed out"
    );
    assert!(!marked(&env, blob_id).await);
    assert_eq!((back.offered, back.repaired), (1, 1));
    assert!(main_whole(&env, blob_id, &before).await);
    drop((engine, ds));
    env.finish().await;
}
