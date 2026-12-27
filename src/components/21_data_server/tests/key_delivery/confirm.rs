//! AC-5 on the main server (D21): a confirmation applies the pending replication verifier only for the pending
//! version and answers "live"; an older or overtaken version answers "not live" and applies nothing; the live version
//! again answers "live" and applies nothing; a revoked server's confirmation applies nothing. Also the ids and version
//! a confirmation records (D20). A database certificate counts as delivered to a data server only once a bundle
//! carrying it is confirmed (AZ-4518, D25).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use contracts::{Confirmed, KeyDelivery, KeyDeliveryError};

use crate::key_delivery::support::{
    DB_CERTIFICATE, DataServer, Env, KEY_ONE, KEY_TWO, NEXT_DB_CERTIFICATE, same_password,
};

const LIVE: Confirmed = Confirmed {
    password_live: true,
};
const NOT_LIVE: Confirmed = Confirmed {
    password_live: false,
};

#[tokio::test]
async fn confirm_records_loaded_ids_and_refuses_a_version_never_sealed() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let revoked = env.data_server_row("revoked", &ds.public, &[]).await;
    let bundle = delivery.sealed_bundle(id).await.expect("seal");

    // Act
    let newer = delivery.confirm(id, bundle.version + 1, &[1, 2]).await;
    let zero = delivery.confirm(id, 0, &[1, 2]).await;
    let after_refusals = env.row(id).await;
    let of_revoked = delivery.confirm(revoked, 1, &[1]).await;
    let confirmed = delivery.confirm(id, bundle.version, &[2, 1, 2]).await;

    // Assert
    assert!(matches!(newer, Err(KeyDeliveryError::NotFound)));
    assert!(matches!(zero, Err(KeyDeliveryError::NotFound)));
    assert_eq!(
        after_refusals,
        (Some(1), Vec::new(), false),
        "a refused confirm changed the row"
    );
    assert!(matches!(of_revoked, Err(KeyDeliveryError::NotFound)));
    assert_eq!(confirmed.expect("confirm the sealed version"), LIVE);
    assert_eq!(env.row(id).await, (Some(1), vec![1, 2], true));
    assert_eq!(
        env.passwords(id).await.3,
        Some(1),
        "confirmed bundle version"
    );
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn only_the_pending_version_applies_its_verifier_and_only_once() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    let older = delivery.sealed_bundle(id).await.expect("seal 1");
    let newer = delivery.sealed_bundle(id).await.expect("seal 2");
    receiver.receive(&newer).await.expect("install 2");
    let password = ds
        .state_file(id, "replication_password.pending")
        .expect("password 2 pending");

    // Act
    let overtaken = delivery.confirm(id, older.version, &[1, 2]).await;
    let after_overtaken = (replication.applied(), env.passwords(id).await);
    let pending = delivery.confirm(id, newer.version, &[1, 2]).await;
    let after_pending = (replication.applied(), env.passwords(id).await);
    let again = delivery.confirm(id, newer.version, &[1, 2]).await;
    let older_again = delivery.confirm(id, older.version, &[1, 2]).await;

    // Assert
    assert_eq!(overtaken.expect("confirm 1"), NOT_LIVE);
    let (applied, (verifier, pending_version, live, confirmed)) = after_overtaken;
    assert!(
        applied.is_empty(),
        "an overtaken version applied a verifier"
    );
    assert!(verifier.is_some());
    assert_eq!((pending_version, live, confirmed), (Some(2), None, Some(1)));
    assert_eq!(pending.expect("confirm 2"), LIVE);
    let (applied, (verifier, pending_version, live, confirmed)) = after_pending;
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].0, id);
    assert!(
        same_password(&applied[0].1, &password),
        "the verifier applied is the one of bundle 2's password"
    );
    assert_eq!(
        (verifier, pending_version, live, confirmed),
        (None, None, Some(2), Some(2))
    );
    assert_eq!(again.expect("confirm 2 again"), LIVE, "a lost reply");
    assert_eq!(older_again.expect("confirm 1 again"), NOT_LIVE);
    assert_eq!(replication.applied().len(), 1, "applied once");
    drop((delivery, receiver));
    env.finish().await;
}

#[tokio::test]
async fn a_revoked_server_confirmation_is_not_found_and_applies_nothing() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let bundle = delivery.sealed_bundle(id).await.expect("seal");
    env.revoke(id).await;

    // Act
    let result = delivery.confirm(id, bundle.version, &[1]).await;

    // Assert
    assert!(
        matches!(result, Err(KeyDeliveryError::NotFound)),
        "{result:?}"
    );
    assert!(replication.applied().is_empty());
    assert_eq!(env.passwords(id).await, (None, None, None, None));
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn an_absent_login_is_unexpected_and_nothing_becomes_live() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let bundle = delivery.sealed_bundle(id).await.expect("seal");
    replication.login_absent.store(true, Ordering::SeqCst);

    // Act
    let result = delivery.confirm(id, bundle.version, &[1]).await;

    // Assert
    assert!(
        matches!(result, Err(KeyDeliveryError::Unexpected(_))),
        "{result:?}"
    );
    let (verifier, pending_version, live, confirmed) = env.passwords(id).await;
    assert!(verifier.is_some(), "the pending verifier stays");
    assert_eq!((pending_version, live, confirmed), (Some(1), None, None));
    assert_eq!(
        env.row(id).await,
        (Some(1), Vec::new(), false),
        "nothing recorded"
    );
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn interleaved_confirmations_never_put_an_older_password_back() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let delivery = Arc::new(delivery);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    delivery.sealed_bundle(id).await.expect("seal 1");
    let first_verifier = env.passwords(id).await.0.expect("verifier 1 pending");
    replication.hold_next.store(true, Ordering::SeqCst);
    let first = tokio::spawn({
        let delivery = Arc::clone(&delivery);
        async move { delivery.confirm(id, 1, &[1]).await }
    });
    // Confirmation 1 has read its pending verifier and is applying it.
    replication.entered.notified().await;

    // Act
    delivery.sealed_bundle(id).await.expect("seal 2");
    let second_verifier = env.passwords(id).await.0.expect("verifier 2 pending");
    let mut second = tokio::spawn({
        let delivery = Arc::clone(&delivery);
        async move { delivery.confirm(id, 2, &[1]).await }
    });
    // Confirmation 2 may overtake confirmation 1 only if confirmations are not ordered: give it the time to.
    let early = tokio::time::timeout(Duration::from_secs(1), &mut second)
        .await
        .ok();
    let overtook = early.is_some();
    replication.release.notify_one();
    let first = first.await.expect("confirmation 1 task");
    let second = match early {
        Some(done) => done,
        None => second.await,
    }
    .expect("confirmation 2 task");

    // Assert
    assert!(!overtook, "confirmation 2 waited for confirmation 1");
    assert_eq!(first.expect("confirm 1"), LIVE);
    assert_eq!(second.expect("confirm 2"), LIVE);
    let applied: Vec<String> = replication
        .applied()
        .into_iter()
        .map(|(_, verifier)| verifier)
        .collect();
    assert_eq!(
        applied,
        vec![first_verifier, second_verifier],
        "no verifier of version 1 after version 2's"
    );
    let (pending, pending_version, live, confirmed) = env.passwords(id).await;
    assert_eq!(
        (pending, pending_version, live, confirmed),
        (None, None, Some(2), Some(2))
    );
    drop((delivery, replication));
    env.finish().await;
}

#[tokio::test]
async fn a_late_confirmation_of_an_older_version_lowers_nothing_and_applies_nothing() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let older = delivery.sealed_bundle(id).await.expect("seal 1");
    let newer = delivery.sealed_bundle(id).await.expect("seal 2");
    delivery
        .confirm(id, newer.version, &[1, 2])
        .await
        .expect("confirm 2");

    // Act
    let late = delivery.confirm(id, older.version, &[1]).await;

    // Assert
    assert_eq!(late.expect("confirm 1 late"), NOT_LIVE);
    assert_eq!(replication.applied().len(), 1, "only version 2 applied");
    let (_, _, live, confirmed) = env.passwords(id).await;
    assert_eq!((live, confirmed), (Some(2), Some(2)));
    assert_eq!(env.row(id).await.1, vec![1, 2], "version 2's key ids stay");
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn a_new_certificate_counts_as_delivered_only_once_its_bundle_is_confirmed() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let renewed: &[u8] = b"-----BEGIN CERTIFICATE-----\nMIIBrenewed\n-----END CERTIFICATE-----\n";
    let first = delivery.sealed_bundle(id).await.expect("seal 1");
    delivery
        .confirm(id, first.version, &[1, 2])
        .await
        .expect("confirm 1");
    let lacking = async |certificate: &[u8]| {
        delivery
            .lacking_certificate(certificate)
            .await
            .expect("certificate gate")
    };
    let before = (
        lacking(DB_CERTIFICATE).await,
        lacking(NEXT_DB_CERTIFICATE).await,
        lacking(renewed).await,
    );

    // Act
    std::fs::write(env.certificate_folder().join("renewed.crt"), renewed)
        .expect("renewed certificate");
    let second = delivery.sealed_bundle(id).await.expect("seal 2");
    let sealed_only = lacking(renewed).await;
    delivery
        .confirm(id, second.version, &[1, 2])
        .await
        .expect("confirm 2");
    let confirmed = lacking(renewed).await;

    // Assert
    assert_eq!(before, (Vec::new(), Vec::new(), vec![id]));
    assert_eq!(
        sealed_only,
        vec![id],
        "a sealed bundle is not yet a delivered one"
    );
    assert!(confirmed.is_empty(), "{confirmed:?}");
    drop(delivery);
    env.finish().await;
}
