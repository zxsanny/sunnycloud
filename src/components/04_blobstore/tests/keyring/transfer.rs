//! AZ-4538 `KeyringTransfer`: the ring sealed on a main server with HPKE and X-Wing (D17), installed into a data
//! server's key folder, anchored by its own key check, and loaded from that folder at the next start. The binding to
//! a data server id and version, the caller's bytes and the reload in place are in `transfer_context` and
//! `transfer_reload`.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use contracts::{BlobError, KeyError, KeyTransferError, SealedRing};
use sunnycloud_blobstore::DataKey;
use uuid::Uuid;

use crate::keyring::support::{Env, KEY_ONE, KEY_TWO, OTHER_KEY, ids};
use crate::keyring::transfer_support::{DataServer, KEY_THREE, main_server};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn a_ring_opens_only_with_its_own_server_key_and_undamaged() {
    // Arrange
    let env = Env::new().await;
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let (a, b) = (DataServer::new(&env, "a"), DataServer::new(&env, "b"));
    let sealed = main
        .seal_ring(&a.public, &a.context(), &[])
        .await
        .expect("seal to a");
    let damage = |index: usize| {
        let mut bytes = sealed.0.clone();
        bytes[index] ^= 0x01;
        SealedRing(bytes)
    };
    let last = sealed.0.len() - 1;
    let (a_context, b_context) = (a.context(), b.context());
    let candidates = [
        (
            "another server",
            b.keyring(&env),
            SealedRing(sealed.0.clone()),
            &b.secret,
            &b_context,
        ),
        (
            "wrong private key",
            a.keyring(&env),
            SealedRing(sealed.0.clone()),
            &b.secret,
            &a_context,
        ),
        (
            "suite id",
            a.keyring(&env),
            damage(0),
            &a.secret,
            &a_context,
        ),
        (
            "encapsulated key",
            a.keyring(&env),
            damage(500),
            &a.secret,
            &a_context,
        ),
        (
            "ciphertext",
            a.keyring(&env),
            damage(last - 40),
            &a.secret,
            &a_context,
        ),
        ("tag", a.keyring(&env), damage(last), &a.secret, &a_context),
        (
            "truncated",
            a.keyring(&env),
            SealedRing(sealed.0[..last].to_vec()),
            &a.secret,
            &a_context,
        ),
        (
            "empty",
            a.keyring(&env),
            SealedRing(Vec::new()),
            &a.secret,
            &a_context,
        ),
    ];

    // Act
    let mut outcomes = Vec::new();
    for (case, keyring, sealed, secret, context) in &candidates {
        let result = keyring.install_sealed_ring(sealed, secret, context).await;
        outcomes.push((*case, matches!(result, Err(KeyTransferError::Rejected))));
    }
    let untouched = (a.files().is_empty(), b.files().is_empty());
    let installed = a
        .keyring(&env)
        .install_sealed_ring(&sealed, &a.secret, &a.context())
        .await;

    // Assert
    assert!(
        outcomes.iter().all(|(_, rejected)| *rejected),
        "{outcomes:?}"
    );
    assert_eq!(untouched, (true, true), "a refused install wrote a file");
    assert_eq!(
        ids(&installed.expect("own key opens").keyring),
        (2, vec![1, 2])
    );
    drop((main, candidates));
    env.finish().await;
}

#[tokio::test]
async fn a_new_id_is_added_known_ids_are_kept_and_the_folder_loads_at_start() {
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
    let before = ds.files();
    let rotated = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO, &KEY_THREE], Some(2)).await;
    let blob = Uuid::new_v4();
    let data_key = DataKey::generate().expect("data key");
    let wrapped = rotated
        .wrap_data_key(blob, &data_key)
        .expect("wrap under 2");
    let sealed = rotated
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2, 3");

    // Act
    let held = ds
        .keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await;
    let after = ds.files();
    let started = ds.keyring(&env);
    let view = started.load_and_verify().await;

    // Assert
    assert_eq!(ids(&held.expect("install").keyring), (2, vec![1, 2, 3]));
    for name in ["1.key", "2.key"] {
        assert_eq!(after.get(name), before.get(name), "{name} was rewritten");
    }
    assert_eq!(
        after.get("3.key").map(|(bytes, _)| bytes.as_slice()),
        Some(&KEY_THREE[..])
    );
    assert_eq!(
        ids(&view.expect("start from the key folder")),
        (2, vec![1, 2, 3])
    );
    let unwrapped = started
        .unwrap_data_key(blob, &wrapped.0, wrapped.1)
        .expect("unwrap");
    assert_eq!(unwrapped.as_bytes(), data_key.as_bytes());
    let folder_mode = fs::metadata(&ds.folder)
        .expect("folder")
        .permissions()
        .mode();
    assert_eq!(folder_mode & 0o777, 0o700);
    for name in ["1.key", "2.key", "3.key", "current"] {
        let mode = fs::metadata(ds.folder.join(name))
            .expect(name)
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
    drop((first, rotated, started));
    env.finish().await;
}

#[tokio::test]
async fn a_known_id_with_other_material_is_key_check_mismatch_and_changes_nothing() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let ours = main_server(&env, "ours", &[&KEY_ONE, &KEY_TWO], None).await;
    let sealed = ours
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal");
    ds.keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("first install");
    let before = ds.files();
    let other = main_server(&env, "other", &[&KEY_ONE, &OTHER_KEY, &KEY_THREE], None).await;
    let changed = other
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal changed id 2");

    // Act
    let result = ds
        .keyring(&env)
        .install_sealed_ring(&changed, &ds.secret, &ds.context())
        .await;

    // Assert
    assert!(
        matches!(result, Err(KeyTransferError::KeyCheckMismatch)),
        "{result:?}"
    );
    assert_eq!(ds.files(), before);
    drop((ours, other));
    env.finish().await;
}

/// The install writes the key files, then the key check, then `current`. A cut is the state left between two of
/// those writes: here the files of the earlier state are put back over a finished install.
async fn installed_twice(env: &Env, ds: &DataServer) -> (Vec<u8>, Vec<u8>, (Uuid, Vec<u8>, i16)) {
    let first = main_server(env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let sealed = first
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2");
    ds.keyring(env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("first install");
    let old_check = fs::read(ds.key_check()).expect("key check");
    let old_current = fs::read(ds.folder.join("current")).expect("current");
    let rotated = main_server(env, "main", &[&KEY_ONE, &KEY_TWO, &KEY_THREE], None).await;
    let blob = Uuid::new_v4();
    let key = DataKey::generate().expect("data key");
    let (wrapped, key_id) = rotated.wrap_data_key(blob, &key).expect("wrap under 3");
    let sealed = rotated
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2, 3");
    ds.keyring(env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("second install");
    (old_check, old_current, (blob, wrapped, key_id))
}

#[tokio::test]
async fn an_install_cut_before_the_key_check_loads_the_old_set() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let (old_check, old_current, (blob, wrapped, key_id)) = installed_twice(&env, &ds).await;
    fs::write(ds.key_check(), &old_check).expect("key check not yet replaced");
    fs::write(ds.folder.join("current"), &old_current).expect("current not yet replaced");
    fs::write(ds.folder.join("4.key.tmp"), [0x44; 7]).expect("a key file cut while written");
    let keyring = ds.keyring(&env);

    // Act
    let view = keyring.load_and_verify().await;
    let unwrap = keyring.unwrap_data_key(blob, &wrapped, key_id);

    // Assert
    assert_eq!(ids(&view.expect("start")), (2, vec![1, 2]));
    assert_eq!(key_id, 3);
    assert!(matches!(unwrap, Err(BlobError::KeyUnavailable)));
    assert_eq!(fs::read(ds.key_check()).expect("key check"), old_check);
    drop(keyring);
    env.finish().await;
}

#[tokio::test]
async fn an_install_cut_after_the_key_check_loads_the_new_set() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let (_, old_current, (blob, wrapped, key_id)) = installed_twice(&env, &ds).await;
    fs::write(ds.folder.join("current"), &old_current).expect("current not yet replaced");
    let keyring = ds.keyring(&env);

    // Act
    let view = keyring.load_and_verify().await;
    let unwrap = keyring.unwrap_data_key(blob, &wrapped, key_id);

    // Assert
    assert_eq!(ids(&view.expect("start")), (2, vec![1, 2, 3]));
    assert!(unwrap.is_ok());
    drop(keyring);
    env.finish().await;
}

#[tokio::test]
async fn a_committed_key_file_that_is_gone_refuses_the_start() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    installed_twice(&env, &ds).await;
    fs::remove_file(ds.folder.join("1.key")).expect("a key file lost after the install");
    let keyring = ds.keyring(&env);

    // Act
    let view = keyring.load_and_verify().await;

    // Assert
    assert!(matches!(view, Err(KeyError::FileMissing)), "{view:?}");
    drop(keyring);
    env.finish().await;
}

#[tokio::test]
async fn the_next_install_restores_a_lost_key_file_of_a_known_id() {
    // Arrange
    let env = Env::new().await;
    let ds = DataServer::new(&env, "ds");
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal 1, 2");
    ds.keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await
        .expect("first install");
    let check_before = fs::read(ds.key_check()).expect("key check");
    fs::remove_file(ds.folder.join("1.key")).expect("a key file lost after the install");

    // Act
    let held = ds
        .keyring(&env)
        .install_sealed_ring(&sealed, &ds.secret, &ds.context())
        .await;
    let view = ds.keyring(&env).load_and_verify().await;

    // Assert
    assert_eq!(ids(&held.expect("install").keyring), (2, vec![1, 2]));
    assert_eq!(
        fs::read(ds.folder.join("1.key")).expect("1.key back"),
        KEY_ONE.to_vec()
    );
    assert_eq!(fs::read(ds.key_check()).expect("key check"), check_before);
    assert_eq!(ids(&view.expect("start")), (2, vec![1, 2]));
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn sealed_bytes_secrets_and_errors_show_no_key_material() {
    // Arrange
    let env = Env::new().await;
    let main = main_server(&env, "main", &[&KEY_ONE, &KEY_TWO], None).await;
    let ds = DataServer::new(&env, "ds");

    // Act
    let sealed = main
        .seal_ring(&ds.public, &ds.context(), &[])
        .await
        .expect("seal");
    let printed = format!(
        "{sealed:?} {:?} {:?} {}",
        ds.secret,
        KeyTransferError::Rejected,
        KeyTransferError::KeyCheckMismatch
    );

    // Assert
    for key in [&KEY_ONE, &KEY_TWO] {
        assert!(!sealed.0.windows(key.len()).any(|window| window == key));
        assert!(!printed.contains(&hex(key)));
    }
    assert!(!printed.contains(&hex(ds.secret.0.as_slice())));
    assert!(
        printed.contains("SealedRing(<sealed>)") && printed.contains("RecipientSecret(<redacted>)")
    );
    drop(main);
    env.finish().await;
}
