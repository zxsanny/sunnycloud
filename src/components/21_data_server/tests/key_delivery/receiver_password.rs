//! AC-5 on the data server (D21): a received bundle's password waits as pending and becomes the live one only on the
//! main server's "live" for its version; "not live" keeps the live password; a pending version left by an earlier run
//! is reported to the next receiver. AC-6 (D20): keys a bundle brings are usable by the same running keyring right
//! after the install, and the ids confirmed are the loaded ones.

use std::sync::Arc;

use contracts::{BlobError, Confirmed, KeyDelivery};
use sunnycloud_blobstore::DataKey;
use uuid::Uuid;

use crate::key_delivery::support::{DataServer, Env, KEY_ONE, KEY_THREE, KEY_TWO, same_password};

const NOT_LIVE: Confirmed = Confirmed {
    password_live: false,
};

#[tokio::test]
async fn the_pending_password_becomes_live_only_on_live() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    let received = receiver
        .receive(&delivery.sealed_bundle(id).await.expect("seal"))
        .await
        .expect("install");
    let password = ds
        .state_file(id, "replication_password.pending")
        .expect("password pending");

    // Act
    let on_not_live = receiver
        .confirmed(received.version, NOT_LIVE)
        .await
        .expect("not live");
    let after_not_live = (
        ds.state_file(id, "replication_password"),
        ds.state_file(id, "pending_version"),
    );
    let answer = delivery
        .confirm(id, received.version, &received.key_ids)
        .await
        .expect("confirm");
    let on_live = receiver
        .confirmed(received.version, answer)
        .await
        .expect("live");

    // Assert
    assert!(!on_not_live);
    assert_eq!(after_not_live, (None, Some("1".to_owned())), "pending kept");
    assert!(answer.password_live && on_live);
    assert_eq!(
        ds.state_file(id, "replication_password"),
        Some(password.clone())
    );
    assert_eq!(ds.state_file(id, "replication_password.pending"), None);
    assert_eq!(ds.state_file(id, "pending_version"), None);
    assert!(same_password(&replication.applied()[0].1, &password));
    drop((delivery, receiver));
    env.finish().await;
}

#[tokio::test]
async fn a_not_live_answer_keeps_the_live_password_and_the_pending_one() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    let first = receiver
        .receive(&delivery.sealed_bundle(id).await.expect("seal 1"))
        .await
        .expect("install 1");
    let answer = delivery
        .confirm(id, first.version, &first.key_ids)
        .await
        .expect("confirm 1");
    receiver
        .confirmed(first.version, answer)
        .await
        .expect("switch to 1");
    let live = ds
        .state_file(id, "replication_password")
        .expect("password 1 live");
    let second = receiver
        .receive(&delivery.sealed_bundle(id).await.expect("seal 2"))
        .await
        .expect("install 2");
    delivery
        .sealed_bundle(id)
        .await
        .expect("seal 3 overtakes 2");
    let pending = ds
        .state_file(id, "replication_password.pending")
        .expect("password 2 pending");

    // Act
    let answer = delivery
        .confirm(id, second.version, &second.key_ids)
        .await
        .expect("confirm 2");
    let switched = receiver
        .confirmed(second.version, answer)
        .await
        .expect("answer applied");

    // Assert
    assert_eq!((answer, switched), (NOT_LIVE, false));
    assert_eq!(ds.state_file(id, "replication_password"), Some(live));
    assert_eq!(
        ds.state_file(id, "replication_password.pending"),
        Some(pending)
    );
    assert_eq!(ds.state_file(id, "pending_version").as_deref(), Some("2"));
    drop((delivery, receiver));
    env.finish().await;
}

#[tokio::test]
async fn a_pending_password_left_by_an_earlier_run_is_reported_and_confirmed_again() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let earlier = ds.receiver(&env, id, &ds.secret);
    let received = earlier
        .receive(&delivery.sealed_bundle(id).await.expect("seal"))
        .await
        .expect("install");
    drop(earlier);
    let password = ds
        .state_file(id, "replication_password.pending")
        .expect("password pending");
    let restarted = ds.receiver(&env, id, &ds.secret);

    // Act
    let left = restarted.pending_version().await.expect("pending version");
    let answer = delivery
        .confirm(id, received.version, &received.key_ids)
        .await
        .expect("confirm again");
    let switched = restarted
        .confirmed(received.version, answer)
        .await
        .expect("switch");
    let left_after = restarted.pending_version().await.expect("pending version");

    // Assert
    assert_eq!(left, Some(1));
    assert!(answer.password_live && switched);
    assert_eq!(ds.state_file(id, "replication_password"), Some(password));
    assert_eq!(left_after, None);
    drop((delivery, restarted));
    env.finish().await;
}

#[tokio::test]
async fn installed_keys_are_usable_at_once_and_confirmed_as_loaded() {
    // Arrange
    let env = Env::new().await;
    let first = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let running = Arc::new(ds.keyring(&env));
    let receiver = ds.receiver_over(id, &ds.secret, running.clone());
    receiver
        .receive(&first.sealed_bundle(id).await.expect("seal 1, 2"))
        .await
        .expect("install 1, 2");
    let rotated_ring = env
        .main_keyring("main", &[&KEY_ONE, &KEY_TWO, &KEY_THREE])
        .await;
    let blob = Uuid::new_v4();
    let data_key = DataKey::generate().expect("data key");
    let (wrapped, key_id) = rotated_ring
        .wrap_data_key(blob, &data_key)
        .expect("wrap under 3");
    let rotated = env.delivery(rotated_ring);
    let bundle = rotated.sealed_bundle(id).await.expect("seal 1, 2, 3");
    let before = running.unwrap_data_key(blob, &wrapped, key_id);

    // Act
    let received = receiver.receive(&bundle).await.expect("install 1, 2, 3");
    let unwrapped = running.unwrap_data_key(blob, &wrapped, key_id);
    rotated
        .confirm(id, received.version, &received.key_ids)
        .await
        .expect("confirm");

    // Assert
    assert_eq!(key_id, 3);
    assert!(matches!(before, Err(BlobError::KeyUnavailable)));
    assert_eq!(
        unwrapped.expect("unwrap under 3 at once").as_bytes(),
        data_key.as_bytes()
    );
    assert_eq!(received.key_ids, vec![1, 2, 3]);
    assert_eq!(
        env.row(id).await.1,
        vec![1, 2, 3],
        "the loaded ids confirmed"
    );
    drop((first, rotated, receiver, running));
    env.finish().await;
}
