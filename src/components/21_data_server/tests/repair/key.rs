//! AC-7: a copy whose record names a key id the data server does not hold yet is "waiting for key": its self-check
//! reports no damage and fetches nothing, and it is not offered when the main server asks for that file, until the
//! key arrives and the copy passes.

use std::fs;
use std::sync::Arc;

use sunnycloud_data_server::{CopyEngine, CopyPorts};

use crate::repair::copy_support::{Env, data, settings};
use crate::repair::link::FakeLink;
use crate::repair::support::{
    copy_file, damage_main, main_file, main_whole, on_disk, repair, self_check,
};

#[tokio::test]
async fn a_copy_under_a_key_not_held_waits_for_key_and_is_offered_only_after_the_key_arrives() {
    // Arrange
    let mut env = Env::new().await;
    let ds = env.data_server("ds").await;
    // The admin made key 2 current before the data server's bundle with it arrived.
    env.rotate_main_key().await;
    let blob_id = env.committed(&data(60, 70_000)).await;
    let stored = on_disk(&main_file(&env, blob_id));
    // The data server already holds the stored bytes (copied before its ring was reinstalled).
    let copy = copy_file(&ds, blob_id);
    fs::create_dir_all(copy.parent().expect("prefix folder")).expect("prefix folders");
    fs::write(&copy, &stored).expect("copy written");
    damage_main(&env, blob_id).await;
    // The link reaches the main server as it runs after the rotation (its ring holds key 2).
    let link = FakeLink::new(
        Arc::clone(&env.main.source),
        Arc::clone(&env.main.intake),
        ds.id,
    );
    let ports = CopyPorts {
        link: link.clone(),
        stored: ds.stored.clone(),
        replica: env.api.clone(),
        space: ds.gauge.clone(),
        clock: env.clock.clone(),
    };
    let engine = CopyEngine::new(ds.id, &ds.staging, &ds.book, ports, settings());

    // Act
    let checked = self_check(&engine).await;
    let waiting = repair(&engine).await;
    let offers_while_waiting = link.state().pieces.clone();
    env.deliver_keys(&ds).await;
    let with_key = repair(&engine).await;

    // Assert
    assert_eq!(
        (checked.checked, checked.damaged, checked.waiting_for_key),
        (0, 0, 1)
    );
    assert!(link.fetched_ids().is_empty(), "nothing fetched again");
    assert_eq!(on_disk(&copy), stored, "the copy stays");
    assert_eq!(waiting.offered, 0);
    assert!(offers_while_waiting.is_empty());
    assert_eq!((with_key.offered, with_key.repaired), (1, 1));
    assert!(main_whole(&env, blob_id, &stored).await);
    drop((engine, link, ds));
    env.finish().await;
}
