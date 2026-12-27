//! AZ-4540 D19 `KeyringTransfer` v2: a bundle is bound to one data server id and version, carries the caller's bytes
//! sealed with the ring, and the key pair is made and checked through the port.

use contracts::{KeyTransferError, RECIPIENT_PUBLIC_KEY_LEN, SealContext};
use uuid::Uuid;

use crate::keyring::support::{Env, KEY_ONE, KEY_TWO, ids};
use crate::keyring::transfer_support::{DataServer, VERSION, main_server};

#[tokio::test]
async fn a_bundle_for_another_data_server_id_or_version_is_rejected_and_writes_nothing() {
    // Arrange
    let env = Env::new().await;
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let ds = DataServer::new(&env, "ds");
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal");
    let wrong = [
        (
            "another data server id",
            SealContext {
                data_server_id: Uuid::new_v4(),
                version: VERSION,
            },
        ),
        (
            "a newer version",
            SealContext {
                data_server_id: ds.id,
                version: VERSION + 1,
            },
        ),
        (
            "an older version",
            SealContext {
                data_server_id: ds.id,
                version: VERSION - 1,
            },
        ),
    ];

    // Act
    let mut outcomes = Vec::new();
    for (case, context) in &wrong {
        let result = ds
            .keyring(&env)
            .install_sealed_ring(&sealed, &ds.secret, context)
            .await;
        outcomes.push((*case, matches!(result, Err(KeyTransferError::Rejected))));
    }
    let untouched = ds.files().is_empty();
    let installed = ds
        .keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await;

    // Assert
    assert!(
        outcomes.iter().all(|(_, rejected)| *rejected),
        "{outcomes:?}"
    );
    assert!(untouched, "a refused install wrote a file");
    assert_eq!(
        ids(&installed.expect("own context opens").keyring),
        (2, vec![1, 2])
    );
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn the_callers_bytes_round_trip_and_are_not_in_the_sealed_bytes() {
    // Arrange
    let env = Env::new().await;
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let ds = DataServer::new(&env, "ds");
    let mut extra = b"replication password and certificate fingerprint ".to_vec();
    extra.extend_from_slice(&[0x5a; 64]);

    // Act
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &extra)
        .await
        .expect("seal");
    let installed = ds
        .keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("install");
    let printed = format!("{installed:?}");

    // Assert
    assert_eq!(installed.extra.as_slice(), extra.as_slice());
    assert!(!sealed.0.windows(16).any(|window| window == &extra[..16]));
    assert!(!sealed.0.windows(16).any(|window| window == [0x5a; 16]));
    assert!(printed.contains("<redacted>") && !printed.contains("replication password"));
    assert_eq!(ids(&installed.keyring), (2, vec![1, 2]));
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn an_empty_extra_round_trips_as_empty() {
    // Arrange
    let env = Env::new().await;
    let main = main_server(&env, "main", &[&KEY_ONE], None).await;
    let ds = DataServer::new(&env, "ds");
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal");

    // Act
    let installed = ds
        .keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("install");

    // Assert
    assert!(installed.extra.is_empty());
    assert_eq!(ids(&installed.keyring), (1, vec![1]));
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn check_recipient_accepts_a_made_key_and_refuses_one_the_kem_refuses() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let keyring = ds.keyring(&env);
    // Every 12-bit ML-KEM coefficient is 4095, above the modulus 3329: the FIPS 203 encapsulation key check fails.
    let refused = [0xff_u8; RECIPIENT_PUBLIC_KEY_LEN];

    // Act
    let made = keyring.check_recipient(&ds.public);
    let other = keyring.new_recipient().expect("second key pair");
    let other_made = keyring.check_recipient(&other.1);
    let bad = keyring.check_recipient(&refused);

    // Assert
    assert!(made && other_made);
    assert!(!bad);
    assert_ne!(other.1, ds.public);
    assert_ne!(other.0.0.as_slice(), ds.secret.0.as_slice());
    drop(keyring);
    env.finish().await;
}
