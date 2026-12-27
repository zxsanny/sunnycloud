//! AC-3 to AC-6: only an enrolled data server's own token is accepted; a rotation hands out a new token and the old
//! one stops at the new one's first use; a revoke refuses the token at once and asks the replication port to remove
//! the login and slot; an enrolment from before a restore of an older database is refused.

use contracts::{
    Actor, DataServerAuthError, DataServerAuthenticator, DataServerEnrolment, Enrolled,
    EnrolmentError,
};
use sc_ids::{TokenKind, new_token, sha256_token};
use sqlx::Connection;
use sunnycloud_data_server::TOKEN_PREFIX;
use uuid::Uuid;

use crate::enrolment::support::{Call, Env, Main, audit_rows};

async fn enrol(main: &Main, name: &str) -> Enrolled {
    let added = main
        .enrolment
        .add(&Actor::Operator, name)
        .await
        .expect("add");
    main.enrolment
        .join(added.join_code.expose(), main.public_key())
        .await
        .expect("join")
}

fn refused(result: &Result<contracts::DataServerIdentity, DataServerAuthError>) -> bool {
    matches!(result, Err(DataServerAuthError::Forbidden))
}

#[tokio::test]
async fn only_its_own_token_is_accepted_among_seven_kinds_of_credential() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let enrolled = enrol(&main, "ds").await;
    let waiting = main
        .enrolment
        .add(&Actor::Operator, "waiting")
        .await
        .expect("add");
    let session = new_token(TokenKind::Session).expect("session");
    let device = new_token(TokenKind::DeviceToken).expect("device");
    let unknown = format!("{TOKEN_PREFIX}{}", "B".repeat(43));
    let others = [
        waiting.join_code.expose(),
        session.expose(),
        device.expose(),
        "wk-current-0123456789abcdef0123456789abcdef",
        unknown.as_str(),
        "",
    ];

    // Act
    let own = main.auth.authenticate(enrolled.token.expose()).await;
    let mut refusals = Vec::new();
    for other in others {
        refusals.push(main.auth.authenticate(other).await);
    }

    // Assert
    let identity = own.expect("own token");
    assert_eq!(identity.id, enrolled.id);
    assert!(identity.rotated_token.is_none());
    for (result, other) in refusals.iter().zip(others) {
        assert!(refused(result), "{other:?} gave {result:?}");
    }
    let listed = main.enrolment.list(&Actor::Operator).await.expect("list");
    let row = listed
        .iter()
        .find(|view| view.id == enrolled.id)
        .expect("listed");
    assert_eq!(row.last_contact_at, Some(main.now()));
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn a_rotation_hands_out_a_new_token_and_the_old_one_stops_at_its_first_use() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let enrolled = enrol(&main, "ds").await;
    let old = enrolled.token.expose();

    // Act
    main.enrolment
        .rotate(&Actor::Operator, enrolled.id)
        .await
        .expect("rotate");
    let first = main
        .auth
        .authenticate(old)
        .await
        .expect("old token before use");
    let lost = first.rotated_token.expect("rotated token");
    let second = main
        .auth
        .authenticate(old)
        .await
        .expect("old token, new one unused");
    let new = second.rotated_token.expect("minted again");
    let switched = main
        .auth
        .authenticate(new.expose())
        .await
        .expect("new token");
    let old_after = main.auth.authenticate(old).await;
    let lost_after = main.auth.authenticate(lost.expose()).await;
    let new_again = main
        .auth
        .authenticate(new.expose())
        .await
        .expect("new token again");

    // Assert
    assert_ne!(lost.expose(), new.expose());
    assert!(new.expose().starts_with(TOKEN_PREFIX));
    assert!(switched.rotated_token.is_none() && new_again.rotated_token.is_none());
    assert!(refused(&old_after) && refused(&lost_after));
    let hashes = format!(
        "SELECT count(*) FROM data_servers WHERE id = '{}' AND pending_token_hash IS NULL \
         AND rotation_requested_at IS NULL AND token_hash = '\\x{}'",
        enrolled.id,
        hex(sha256_token(new.expose()).as_bytes())
    );
    assert_eq!(env.count(&hashes).await, 1);
    let rotations = audit_rows("data_server_token_rotation_requested", enrolled.id);
    assert_eq!(env.count(&rotations).await, 1);
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn revoking_refuses_the_token_at_once_and_asks_to_remove_replication_leaving_others_alone() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let target = enrol(&main, "target").await;
    let other = enrol(&main, "other").await;
    main.enrolment
        .rotate(&Actor::Operator, target.id)
        .await
        .expect("rotate");
    let pending = main
        .auth
        .authenticate(target.token.expose())
        .await
        .expect("mint");
    let pending = pending.rotated_token.expect("pending token");
    set_pending_verifier(&env, target.id).await;
    let revoked_at = main.now();

    // Act
    main.enrolment
        .revoke(&Actor::Operator, target.id)
        .await
        .expect("revoke");
    let calls_at_return = main.replication.calls();
    let old = main.auth.authenticate(target.token.expose()).await;
    let rotated = main.auth.authenticate(pending.expose()).await;
    let untouched = main.auth.authenticate(other.token.expose()).await;
    let twice = main.enrolment.revoke(&Actor::Operator, target.id).await;
    let rotate_revoked = main.enrolment.rotate(&Actor::Operator, target.id).await;

    // Assert
    assert!(refused(&old) && refused(&rotated));
    assert_eq!(untouched.expect("other server").id, other.id);
    assert_eq!(calls_at_return.last(), Some(&Call::Remove(target.id)));
    assert!(!calls_at_return.contains(&Call::Remove(other.id)));
    assert!(matches!(twice, Err(EnrolmentError::NotFound)));
    assert!(matches!(rotate_revoked, Err(EnrolmentError::NotFound)));
    let cleared = format!(
        "SELECT count(*) FROM data_servers WHERE id = '{}' AND state = 'revoked' \
         AND token_hash IS NULL AND pending_token_hash IS NULL AND pending_password_verifier IS NULL",
        target.id
    );
    assert_eq!(env.count(&cleared).await, 1);
    let listed = main.enrolment.list(&Actor::Operator).await.expect("list");
    let row = listed
        .iter()
        .find(|view| view.id == target.id)
        .expect("listed");
    assert_eq!(row.revoked_at, Some(revoked_at));
    assert_eq!(
        env.count(&audit_rows("data_server_revoked", target.id))
            .await,
        1
    );
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn enrolments_made_before_a_restore_of_an_older_database_are_refused() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let revoked = enrol(&main, "revoked").await;
    let kept = enrol(&main, "kept").await;
    main.enrolment
        .revoke(&Actor::Operator, revoked.id)
        .await
        .expect("revoke");
    // The restored backup was made before the revoke: the row is enrolled again with its old token hash.
    restore_enrolled_row(&env, &revoked).await;
    main.epoch.restore();

    // Act
    let revived = main.auth.authenticate(revoked.token.expose()).await;
    let before_restore = main.auth.authenticate(kept.token.expose()).await;
    let after = enrol(&main, "after").await;
    let enrolled_after = main.auth.authenticate(after.token.expose()).await;
    let listed = main.enrolment.list(&Actor::Operator).await.expect("list");

    // Assert
    assert!(refused(&revived), "{revived:?}");
    assert!(refused(&before_restore), "{before_restore:?}");
    assert_eq!(
        enrolled_after.expect("enrolled after the restore").id,
        after.id
    );
    let needing: Vec<_> = listed
        .iter()
        .filter(|view| view.needs_new_enrolment)
        .map(|view| view.id)
        .collect();
    let mut expected = vec![revoked.id, kept.id];
    expected.sort();
    let mut needing = needing;
    needing.sort();
    assert_eq!(needing, expected, "listed as needing a new enrolment");
    drop(main);
    env.finish().await;
}

/// A pending replication verifier, as a sealed bundle waiting for its confirmation leaves it (AZ-4540).
async fn set_pending_verifier(env: &Env, id: Uuid) {
    owner_exec(
        env,
        "UPDATE data_servers SET pending_password_verifier = 'SCRAM-SHA-256$4096:c2FsdA==$a:b', \
         pending_password_version = 1 WHERE id = $1",
        id,
        None,
    )
    .await;
}

async fn restore_enrolled_row(env: &Env, enrolled: &Enrolled) {
    let hash = sha256_token(enrolled.token.expose()).into_bytes().to_vec();
    owner_exec(
        env,
        "UPDATE data_servers SET state = 'enrolled', token_hash = $2, revoked_at = NULL WHERE id = $1",
        enrolled.id,
        Some(hash),
    )
    .await;
}

async fn owner_exec(env: &Env, sql: &'static str, id: Uuid, hash: Option<Vec<u8>>) {
    let mut conn = env.db.conn_as(sc_testdb::MIGRATOR).await;
    let query = sqlx::query(sql).bind(id);
    let query = match hash {
        Some(hash) => query.bind(hash),
        None => query,
    };
    query.execute(&mut conn).await.expect("owner statement");
    conn.close().await.expect("close owner connection");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn last_contact_moves_only_when_it_is_thirty_seconds_old() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let enrolled = enrol(&main, "contact").await;
    main.auth
        .authenticate(enrolled.token.expose())
        .await
        .expect("first contact");
    let first = main.now();

    // Act
    main.clock.tick(std::time::Duration::from_secs(29));
    main.auth
        .authenticate(enrolled.token.expose())
        .await
        .expect("within 30 s");
    let kept = last_contact(&main, enrolled.id).await;
    main.clock.tick(std::time::Duration::from_secs(1));
    main.auth
        .authenticate(enrolled.token.expose())
        .await
        .expect("after 30 s");
    let moved = last_contact(&main, enrolled.id).await;

    // Assert
    assert_eq!(kept, Some(first));
    assert_eq!(moved, Some(main.now()));
    drop(main);
    env.finish().await;
}

async fn last_contact(main: &Main, id: Uuid) -> Option<sc_clock::Timestamp> {
    main.enrolment
        .list(&Actor::Operator)
        .await
        .expect("list")
        .into_iter()
        .find(|view| view.id == id)
        .and_then(|view| view.last_contact_at)
}

/// The row's `xmin` and `xmax`: an update changes the first, a row lock the second.
async fn row_versions(env: &Env, id: Uuid) -> (String, String) {
    let mut conn = env.db.admin().await;
    let versions = sqlx::query_as("SELECT xmin::text, xmax::text FROM data_servers WHERE id = $1")
        .bind(id)
        .fetch_one(&mut conn)
        .await
        .expect("row versions");
    conn.close().await.expect("close admin connection");
    versions
}

#[tokio::test]
async fn a_plain_contact_within_thirty_seconds_neither_writes_nor_locks_the_row() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let enrolled = enrol(&main, "quiet").await;
    main.auth
        .authenticate(enrolled.token.expose())
        .await
        .expect("first contact");
    let before = row_versions(&env, enrolled.id).await;

    // Act
    main.clock.tick(std::time::Duration::from_secs(10));
    let mut accepted = Vec::new();
    for _ in 0..3 {
        accepted.push(
            main.auth
                .authenticate(enrolled.token.expose())
                .await
                .is_ok(),
        );
    }
    let after = row_versions(&env, enrolled.id).await;

    // Assert
    assert_eq!(accepted, vec![true; 3]);
    assert_eq!(after, before, "no write and no row lock");
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn two_concurrent_requests_during_a_rotation_are_both_accepted_and_a_handed_out_token_works()
{
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let enrolled = enrol(&main, "race").await;
    main.enrolment
        .rotate(&Actor::Operator, enrolled.id)
        .await
        .expect("rotate");

    // Act
    let (first, second) = tokio::join!(
        main.auth.authenticate(enrolled.token.expose()),
        main.auth.authenticate(enrolled.token.expose())
    );

    // Assert
    let tokens: Vec<_> = [first, second]
        .into_iter()
        .map(|result| result.expect("accepted").rotated_token)
        .collect();
    assert!(tokens.iter().any(Option::is_some), "a token is handed out");
    let mut works = false;
    for token in tokens.into_iter().flatten() {
        works |= main.auth.authenticate(token.expose()).await.is_ok();
    }
    assert!(works, "the token minted last works");
    drop(main);
    env.finish().await;
}
