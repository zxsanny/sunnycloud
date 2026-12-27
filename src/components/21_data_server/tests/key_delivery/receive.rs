//! AC-2: a bundle older than the one held, one whose ring the data server's own key check does not anchor, damaged
//! bytes and malformed extra bytes are `BundleRejected`; the key folder, the key check, the version and the secrets
//! stay as they were.

use contracts::{DataServerRunError, KeyDelivery, SealContext, SealedBundle};

use crate::key_delivery::support::{DataServer, Env, KEY_ONE, KEY_TWO, OTHER_KEY};

#[tokio::test]
async fn an_older_version_is_rejected_and_changes_nothing() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let older = delivery.sealed_bundle(id).await.expect("seal 1");
    let newer = delivery.sealed_bundle(id).await.expect("seal 2");
    let receiver = ds.receiver(&env, id, &ds.secret);
    receiver.receive(&newer).await.expect("install 2");
    let before = ds.files();

    // Act
    let result = receiver.receive(&older).await;

    // Assert
    assert!(
        matches!(result, Err(DataServerRunError::BundleRejected)),
        "{result:?}"
    );
    assert_eq!(ds.files(), before);
    drop((delivery, receiver));
    env.finish().await;
}

#[tokio::test]
async fn a_ring_the_key_check_does_not_anchor_is_rejected_and_changes_nothing() {
    // Arrange
    let env = Env::new().await;
    let main = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let forged = env.delivery(env.main_keyring("forged", &[&OTHER_KEY, &KEY_TWO]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    receiver
        .receive(&main.sealed_bundle(id).await.expect("seal"))
        .await
        .expect("install");
    let before = ds.files();
    let unanchored = forged
        .sealed_bundle(id)
        .await
        .expect("forged seal, a newer version");

    // Act
    let result = receiver.receive(&unanchored).await;

    // Assert
    assert_eq!(unanchored.version, 2);
    assert!(
        matches!(result, Err(DataServerRunError::BundleRejected)),
        "{result:?}"
    );
    assert_eq!(ds.files(), before);
    drop((main, forged, receiver));
    env.finish().await;
}

#[tokio::test]
async fn damaged_bytes_are_rejected_and_change_nothing() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    receiver
        .receive(&delivery.sealed_bundle(id).await.expect("seal 1"))
        .await
        .expect("install 1");
    let before = ds.files();
    let next = delivery.sealed_bundle(id).await.expect("seal 2");
    let last = next.sealed.len() - 1;
    let damaged = |index: usize| {
        let mut sealed = next.sealed.clone();
        sealed[index] ^= 0x01;
        SealedBundle {
            version: next.version,
            sealed,
        }
    };
    let cases = [
        ("suite id", damaged(0)),
        ("encapsulated key", damaged(500)),
        ("ciphertext", damaged(last - 40)),
        ("tag", damaged(last)),
        (
            "truncated",
            SealedBundle {
                version: next.version,
                sealed: next.sealed[..last].to_vec(),
            },
        ),
        (
            "empty",
            SealedBundle {
                version: next.version,
                sealed: Vec::new(),
            },
        ),
    ];

    // Act
    let mut outcomes = Vec::new();
    for (case, bundle) in &cases {
        let result = receiver.receive(bundle).await;
        outcomes.push((
            *case,
            matches!(result, Err(DataServerRunError::BundleRejected)),
        ));
    }

    // Assert
    assert!(
        outcomes.iter().all(|(_, rejected)| *rejected),
        "{outcomes:?}"
    );
    assert_eq!(ds.files(), before);
    drop((delivery, receiver));
    env.finish().await;
}

#[tokio::test]
async fn malformed_extra_bytes_are_rejected_and_the_state_does_not_change() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let sealer = env.main_keyring("main", &[&KEY_ONE]).await;
    let ds = DataServer::new(&env, "ds");
    let id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let receiver = ds.receiver(&env, id, &ds.secret);
    receiver
        .receive(&delivery.sealed_bundle(id).await.expect("seal 1"))
        .await
        .expect("install 1");
    let before = ds.files();
    let context = SealContext {
        data_server_id: id,
        version: 2,
    };
    let mut cases = Vec::new();
    for extra in [
        &b""[..],
        b"SCKB",
        b"junk-bytes",
        b"SCKB\x01\x00\x01p\x00\x00\x00\xff",
    ] {
        let ring = sealer
            .seal_ring(&ds.public, &context, extra)
            .await
            .expect("seal with other extra bytes");
        cases.push(SealedBundle {
            version: 2,
            sealed: ring.0,
        });
    }

    // Act
    let mut outcomes = Vec::new();
    for bundle in &cases {
        let result = receiver.receive(bundle).await;
        outcomes.push(matches!(result, Err(DataServerRunError::BundleRejected)));
    }

    // Assert
    assert_eq!(outcomes, vec![true; 4]);
    assert_eq!(
        ds.files(),
        before,
        "the same ring: no key and no state changed"
    );
    drop((delivery, sealer, receiver));
    env.finish().await;
}

#[tokio::test]
async fn after_a_new_enrolment_the_first_bundle_is_accepted_although_an_older_id_held_a_higher_version()
 {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let ds = DataServer::new(&env, "ds");
    let old_id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let old = ds.receiver(&env, old_id, &ds.secret);
    for _ in 0..2 {
        old.receive(&delivery.sealed_bundle(old_id).await.expect("seal"))
            .await
            .expect("install under the old id");
    }
    env.revoke(old_id).await;
    let new_id = env.data_server_row("enrolled", &ds.public, &[]).await;
    let first = delivery
        .sealed_bundle(new_id)
        .await
        .expect("seal 1 of the new id");
    let receiver = ds.receiver(&env, new_id, &ds.secret);

    // Act
    let received = receiver.receive(&first).await;

    // Assert
    assert_eq!(first.version, 1);
    assert_eq!(received.expect("first bundle of the new id").version, 1);
    assert_eq!(
        ds.state_file(new_id, "bundle_version").as_deref(),
        Some("1")
    );
    assert_eq!(
        ds.state_file(old_id, "bundle_version").as_deref(),
        Some("2"),
        "the old id's folder is left as it was"
    );
    assert_eq!(receiver.state_folder(), ds.state_of(new_id));
    drop((delivery, old, receiver));
    env.finish().await;
}
