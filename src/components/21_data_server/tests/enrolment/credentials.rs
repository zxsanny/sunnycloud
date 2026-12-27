//! The data server's credentials folder: the seed of a key pair made by 04, then the id and the token the join
//! answered, readable by its own account only (folder 0700, files 0600); a new key pair forgets an old enrolment.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use contracts::{Actor, DataServerAuthenticator, DataServerEnrolment};
use sunnycloud_data_server::DataServerCredentials;

use crate::enrolment::support::{DataServer, Env, Main};

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

#[tokio::test]
async fn the_seed_id_and_token_are_kept_owner_only_and_a_new_pair_forgets_the_old_enrolment() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let server = DataServer::new(&env, "ds");
    let folder = env.scratch.join("ds").join("credentials");
    let credentials = DataServerCredentials::new(folder.clone(), Arc::new(server.keyring(&env)));
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");

    // Act
    let before = credentials.enrolment().await.expect("read before join");
    let public = credentials.make_key_pair().await.expect("key pair");
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), public)
        .await
        .expect("join");
    credentials.keep_enrolment(&enrolled).await.expect("keep");
    let kept = credentials
        .enrolment()
        .await
        .expect("read")
        .expect("enrolment");
    let seed = credentials
        .secret()
        .await
        .expect("read seed")
        .expect("seed");
    credentials.make_key_pair().await.expect("second key pair");
    let forgotten = credentials.enrolment().await.expect("read after new pair");

    // Assert
    assert!(before.is_none());
    assert_eq!(kept.0, enrolled.id);
    assert_eq!(kept.1.len(), 1);
    assert_eq!(kept.1[0].expose(), enrolled.token.expose());
    assert_eq!(seed.0.len(), 32);
    assert!(forgotten.is_none());
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join("recipient_seed")), 0o600);
    let names: Vec<_> = fs::read_dir(&folder)
        .expect("folder")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("recipient_seed")]);
    drop((main, credentials));
    env.finish().await;
}

#[tokio::test]
async fn the_id_and_token_files_are_owner_only() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let server = DataServer::new(&env, "ds");
    let folder = env.scratch.join("ds").join("credentials");
    let credentials = DataServerCredentials::new(folder.clone(), Arc::new(server.keyring(&env)));
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");
    let public = credentials.make_key_pair().await.expect("key pair");
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), public)
        .await
        .expect("join");

    // Act
    credentials.keep_enrolment(&enrolled).await.expect("keep");

    // Assert
    for name in ["recipient_seed", "data_server_id", "token"] {
        assert_eq!(mode(&folder.join(name)), 0o600, "{name}");
    }
    drop((main, credentials));
    env.finish().await;
}

/// The tokens a restarted data server would offer, as text, current first.
async fn offered(folder: &std::path::Path, server: &DataServer, env: &Env) -> Vec<String> {
    let restarted = DataServerCredentials::new(folder.to_path_buf(), Arc::new(server.keyring(env)));
    let (_, tokens) = restarted
        .enrolment()
        .await
        .expect("read")
        .expect("enrolment");
    tokens
        .iter()
        .map(|token| token.expose().to_owned())
        .collect()
}

#[tokio::test]
async fn a_rotated_token_keeps_the_previous_one_across_a_restart_until_the_new_one_is_accepted() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let server = DataServer::new(&env, "ds");
    let folder = env.scratch.join("ds").join("credentials");
    let credentials = DataServerCredentials::new(folder.clone(), Arc::new(server.keyring(&env)));
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");
    let public = credentials.make_key_pair().await.expect("key pair");
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), public)
        .await
        .expect("join");
    credentials.keep_enrolment(&enrolled).await.expect("keep");
    let old = enrolled.token.expose().to_owned();
    main.enrolment
        .rotate(&Actor::Operator, enrolled.id)
        .await
        .expect("rotate");
    let rotated = main
        .auth
        .authenticate(&old)
        .await
        .expect("old token")
        .rotated_token
        .expect("rotated token");

    // Act
    credentials
        .keep_rotated(&rotated)
        .await
        .expect("keep rotated");
    let after_restart = offered(&folder, &server, &env).await;
    let previous_mode = mode(&folder.join("token.previous"));
    let accepted = main.auth.authenticate(rotated.expose()).await;
    credentials
        .rotation_accepted(&rotated)
        .await
        .expect("rotation accepted");
    let after_acceptance = offered(&folder, &server, &env).await;

    // Assert
    assert_eq!(
        after_restart,
        vec![rotated.expose().to_owned(), old.clone()]
    );
    assert_eq!(previous_mode, 0o600);
    assert_eq!(accepted.expect("rotated token accepted").id, enrolled.id);
    assert_eq!(after_acceptance, vec![rotated.expose().to_owned()]);
    assert!(!folder.join("token.previous").exists());
    drop((main, credentials));
    env.finish().await;
}

#[tokio::test]
async fn a_token_minted_twice_does_not_lock_the_data_server_out_after_a_restart() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let server = DataServer::new(&env, "ds");
    let folder = env.scratch.join("ds").join("credentials");
    let credentials = DataServerCredentials::new(folder.clone(), Arc::new(server.keyring(&env)));
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");
    let public = credentials.make_key_pair().await.expect("key pair");
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), public)
        .await
        .expect("join");
    credentials.keep_enrolment(&enrolled).await.expect("keep");
    main.enrolment
        .rotate(&Actor::Operator, enrolled.id)
        .await
        .expect("rotate");
    // Two requests with the old token: the second mints again, so the first rotated token is no longer known.
    let first = main.auth.authenticate(enrolled.token.expose()).await;
    let second = main.auth.authenticate(enrolled.token.expose()).await;
    let first = first.expect("first").rotated_token.expect("first rotated");
    second
        .expect("second")
        .rotated_token
        .expect("second rotated");
    credentials
        .keep_rotated(&first)
        .await
        .expect("keep the stale one");

    // Act
    let mut outcomes = Vec::new();
    for token in offered(&folder, &server, &env).await {
        outcomes.push(main.auth.authenticate(&token).await.is_ok());
    }

    // Assert
    assert_eq!(
        outcomes,
        vec![false, true],
        "the previous token still works"
    );
    drop((main, credentials));
    env.finish().await;
}
