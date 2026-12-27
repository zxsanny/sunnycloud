//! AC-1: the bundle opens only for its own data server's key pair, id and version, and carries the ring, the
//! current id, the key check file and a fresh replication password, which waits on the main server only as a
//! verifier; the login's password does not change at the seal (D21).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use contracts::{DataServerRunError, KeyDelivery, KeyDeliveryError, SealedBundle};
use uuid::Uuid;

use crate::key_delivery::support::{
    DB_CERTIFICATE, DataServer, Env, KEY_ONE, KEY_TWO, NEXT_DB_CERTIFICATE, same_password,
};

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[tokio::test]
async fn a_bundle_opens_only_with_its_own_key_pair_id_and_version() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let (ds, other) = (DataServer::new(&env, "ds"), DataServer::new(&env, "other"));
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let bundle = delivery.sealed_bundle(id).await.expect("seal");
    let changed_version = SealedBundle {
        version: bundle.version + 1,
        sealed: bundle.sealed.clone(),
    };
    let copy = |bundle: &SealedBundle| SealedBundle {
        version: bundle.version,
        sealed: bundle.sealed.clone(),
    };
    let refusals = [
        (
            "wrong key pair",
            ds.receiver(&env, id, &other.secret),
            copy(&bundle),
        ),
        (
            "wrong data server id",
            ds.receiver(&env, Uuid::new_v4(), &ds.secret),
            copy(&bundle),
        ),
        (
            "changed clear version",
            ds.receiver(&env, id, &ds.secret),
            changed_version,
        ),
    ];

    // Act
    let mut outcomes = Vec::new();
    for (case, receiver, bundle) in &refusals {
        let result = receiver.receive(bundle).await;
        outcomes.push((
            *case,
            matches!(result, Err(DataServerRunError::BundleRejected)),
        ));
    }
    let untouched = ds.files().is_empty();
    let opened = ds.receiver(&env, id, &ds.secret).receive(&bundle).await;

    // Assert
    assert!(
        outcomes.iter().all(|(_, rejected)| *rejected),
        "{outcomes:?}"
    );
    assert!(untouched, "a refused bundle wrote a file");
    let received = opened.expect("the right key pair, id and version open it");
    assert_eq!((received.version, received.key_ids), (1, vec![1, 2]));
    drop(refusals);
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn the_bundle_carries_ring_current_id_key_check_and_a_fresh_password() {
    // Arrange
    let env = Env::new().await;
    let (delivery, replication) =
        env.recorded_delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);

    // Act
    let first = delivery.sealed_bundle(id).await.expect("first seal");
    receiver.receive(&first).await.expect("open first");
    let first_password = ds.state_file(id, "replication_password.pending");
    let second = delivery.sealed_bundle(id).await.expect("second seal");
    let received = receiver.receive(&second).await.expect("open second");
    let password = ds.state_file(id, "replication_password.pending");

    // Assert
    assert_eq!(
        (first.version, second.version),
        (1, 2),
        "version rises by one per seal"
    );
    assert_eq!(env.row(id).await.0, Some(2));
    assert_eq!(received.key_ids, vec![1, 2]);
    assert_eq!(fs::read(ds.folder.join("1.key")).expect("key 1"), KEY_ONE);
    assert_eq!(fs::read(ds.folder.join("2.key")).expect("key 2"), KEY_TWO);
    assert_eq!(
        fs::read_to_string(ds.folder.join("current"))
            .expect("current")
            .trim(),
        "2"
    );
    assert!(
        ds.volume.join(".keycheck").exists(),
        "key check file installed"
    );
    let (first_password, password) = (
        first_password.expect("first password pending"),
        password.expect("second password pending"),
    );
    assert_ne!(first_password, password, "a fresh password per seal");
    let (verifier, pending_version, live_version, _) = env.passwords(id).await;
    let verifier = verifier.expect("verifier pending on the main server");
    assert_eq!((pending_version, live_version), (Some(2), None));
    assert!(
        same_password(&verifier, &password),
        "the second seal's password waits"
    );
    assert!(
        !verifier.contains(&password),
        "the main server stores no password"
    );
    assert!(
        replication.applied().is_empty(),
        "the login's password does not change at the seal"
    );
    assert_eq!(ds.state_file(id, "pending_version").as_deref(), Some("2"));
    assert_eq!(
        ds.state_file(id, "replication_password"),
        None,
        "nothing live yet"
    );
    assert_eq!(ds.state_file(id, "bundle_version").as_deref(), Some("2"));
    assert_eq!(
        fs::read(ds.state_of(id).join("db_certificates.pem")).expect("certificates kept"),
        [DB_CERTIFICATE, NEXT_DB_CERTIFICATE, b"\n"].concat(),
        "the database certificate travels in the bundle (D25)"
    );
    let hex = id.simple().to_string();
    assert_eq!(
        ds.state_file(id, "replication_login"),
        Some(format!("ds_repl_{hex}")),
        "the login name travels in the bundle (D26)"
    );
    assert_eq!(
        ds.state_file(id, "replication_slot"),
        Some(format!("ds_slot_{hex}"))
    );
    let mode = |path| fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode(ds.state_of(id)), 0o700);
    for name in [
        "replication_password.pending",
        "db_certificates.pem",
        "replication_login",
        "replication_slot",
        "pending_version",
        "bundle_version",
    ] {
        assert_eq!(mode(ds.state_of(id).join(name)), 0o600, "{name}");
    }
    for bundle in [&first, &second] {
        assert!(!contains(&bundle.sealed, &KEY_ONE) && !contains(&bundle.sealed, &KEY_TWO));
        assert!(!contains(&bundle.sealed, first_password.as_bytes()));
        assert!(!contains(&bundle.sealed, password.as_bytes()));
    }
    drop((delivery, receiver));
    env.finish().await;
}

#[tokio::test]
async fn unknown_waiting_and_revoked_servers_get_no_bundle() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let waiting = env
        .data_server_row("waiting_for_join", &ds.public, &[])
        .await;
    let revoked = env.data_server_row("revoked", &ds.public, &[1]).await;

    // Act
    let mut outcomes = Vec::new();
    for id in [Uuid::new_v4(), waiting, revoked] {
        outcomes.push(matches!(
            delivery.sealed_bundle(id).await,
            Err(KeyDeliveryError::NotFound)
        ));
    }

    // Assert
    assert_eq!(outcomes, vec![true, true, true]);
    assert_eq!(
        env.count(
            "SELECT count(*) FROM data_servers \
             WHERE bundle_version IS NOT NULL OR pending_password_verifier IS NOT NULL"
        )
        .await,
        0
    );
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn debug_of_a_bundle_and_of_the_errors_shows_no_secret() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let other = DataServer::new(&env, "other");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let bundle = delivery.sealed_bundle(id).await.expect("seal");

    // Act
    let refused = ds.receiver(&env, id, &other.secret).receive(&bundle).await;
    let received = ds.receiver(&env, id, &ds.secret).receive(&bundle).await;
    let password = ds
        .state_file(id, "replication_password.pending")
        .expect("password pending");
    let printed = format!("{bundle:?} {refused:?} {received:?} {:?}", ds.secret);

    // Assert
    assert!(
        printed.contains("<sealed>") && printed.contains("<redacted>"),
        "{printed}"
    );
    let sealed_hex: String = bundle.sealed[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert!(!printed.contains(&sealed_hex), "{printed}");
    assert!(!printed.contains(&password), "{printed}");
    assert!(!printed.contains("[17, 17"), "key bytes printed: {printed}");
    drop(delivery);
    env.finish().await;
}
