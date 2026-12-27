//! AZ-4540 D20: after an install commits, the running keyring reloads from the committed key folder and serves the
//! new keys at once; a reload failure keeps the ring that was loaded.
//! `loaded_ring` names the ids of the ring loaded at that moment (cumulative review of batches 167 to 170).

use std::fs;

use contracts::{BlobError, KeyError, KeyTransferError, KeyringTransfer};
use sunnycloud_blobstore::DataKey;
use uuid::Uuid;

use crate::keyring::support::{Env, KEY_ONE, KEY_TWO, OTHER_KEY, ids};
use crate::keyring::transfer_support::{DataServer, KEY_THREE, main_server};

#[tokio::test]
async fn the_same_keyring_serves_a_new_key_right_after_the_install() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let first = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let sealed = first
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2");
    ds.keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("first install");
    let running = ds.keyring(&env);
    running.load_and_verify().await.expect("data server start");
    let rotated = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO, &KEY_THREE], Some(3)).await;
    let blob = Uuid::new_v4();
    let data_key = DataKey::generate().expect("data key");
    let (wrapped, key_id) = rotated
        .wrap_data_key(blob, &data_key)
        .expect("wrap under 3");
    let sealed = rotated
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2, 3");
    let before = running.unwrap_data_key(blob, &wrapped, key_id);

    // Act
    let installed = running
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("second install");
    let unwrapped = running.unwrap_data_key(blob, &wrapped, key_id);
    let loaded = running.load_and_verify().await.expect("loaded ring");
    let (_, new_wrap_id) = running
        .wrap_data_key(Uuid::new_v4(), &data_key)
        .expect("wrap on the data server");

    // Assert
    assert!(matches!(before, Err(BlobError::KeyUnavailable)));
    assert_eq!(key_id, 3);
    assert_eq!(
        unwrapped.expect("unwrap under 3").as_bytes(),
        data_key.as_bytes()
    );
    assert_eq!(ids(&installed.keyring), (3, vec![1, 2, 3]));
    assert_eq!(ids(&installed.keyring), ids(&loaded));
    assert_eq!(new_wrap_id, 3);
    drop((first, rotated, running));
    env.finish().await;
}

#[tokio::test]
async fn a_fresh_data_server_whose_start_found_no_keys_installs_and_then_unwraps() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let blob = Uuid::new_v4();
    let data_key = DataKey::generate().expect("data key");
    let (wrapped, key_id) = main.wrap_data_key(blob, &data_key).expect("wrap under 2");
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal");
    let fresh = ds.keyring(&env);
    let start = fresh.load_and_verify().await;

    // Act
    let installed = fresh
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await;
    let unwrapped = fresh.unwrap_data_key(blob, &wrapped, key_id);
    let loaded = fresh.load_and_verify().await;

    // Assert
    assert!(matches!(start, Err(KeyError::FileMissing)), "{start:?}");
    assert_eq!(
        ids(&installed.expect("first install").keyring),
        (2, vec![1, 2])
    );
    assert_eq!(
        unwrapped.expect("unwrap under 2").as_bytes(),
        data_key.as_bytes()
    );
    assert_eq!(ids(&loaded.expect("loaded ring")), (2, vec![1, 2]));
    drop((main, fresh));
    env.finish().await;
}

/// The reload fails because a committed key file holds other key material than the key check vouches for: the
/// install leaves known ids' files alone, so the damage is first read by the reload, as by the start.
#[tokio::test]
async fn a_reload_failure_keeps_the_loaded_ring_and_is_unexpected() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let first = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let blob = Uuid::new_v4();
    let data_key = DataKey::generate().expect("data key");
    let (wrapped_two, two) = first.wrap_data_key(blob, &data_key).expect("wrap under 2");
    let sealed = first
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2");
    let running = ds.keyring(&env);
    running
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("first install");
    let rotated = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO, &KEY_THREE], Some(3)).await;
    let (wrapped_three, three) = rotated
        .wrap_data_key(blob, &data_key)
        .expect("wrap under 3");
    let sealed = rotated
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2, 3");
    fs::write(ds.folder.join("1.key"), OTHER_KEY).expect("a committed key file damaged");

    // Act
    let result = running
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await;
    let under_two = running.unwrap_data_key(blob, &wrapped_two, two);
    let under_three = running.unwrap_data_key(blob, &wrapped_three, three);
    let loaded = running.load_and_verify().await;
    let next_start = ds.keyring(&env).load_and_verify().await;

    // Assert
    assert!(
        matches!(result, Err(KeyTransferError::Unexpected(_))),
        "{result:?}"
    );
    assert_eq!(
        under_two.expect("old ring still serves 2").as_bytes(),
        data_key.as_bytes()
    );
    assert!(matches!(under_three, Err(BlobError::KeyUnavailable)));
    assert_eq!(ids(&loaded.expect("old ring")), (2, vec![1, 2]));
    assert!(
        ds.folder.join("3.key").exists(),
        "the install was committed"
    );
    assert!(
        matches!(next_start, Err(KeyError::KeyCheckMismatch)),
        "{next_start:?}"
    );
    drop((first, rotated, running));
    env.finish().await;
}

#[tokio::test]
async fn the_loaded_ring_names_the_ids_of_the_running_ring_and_nothing_before_a_load() {
    // Arrange
    let env = Env::new().await;
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let not_loaded = env.keyring_with_key(&KEY_ONE);

    // Act
    let loaded = KeyringTransfer::loaded_ring(&main);
    let before = KeyringTransfer::loaded_ring(&not_loaded);

    // Assert
    assert_eq!(loaded.map(|ring| ring.key_ids), Some(vec![1, 2]));
    assert_eq!(before, None);
    drop((main, not_loaded));
    env.finish().await;
}
