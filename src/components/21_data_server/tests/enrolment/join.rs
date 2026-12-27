//! AC-1 and AC-2: a join code is long, random, single use and short-lived, stored only as a hash; the exchange gives
//! the data server its own token, stored only as a hash; every refusal looks the same, creates nothing and is counted.

use std::time::Duration;

use contracts::{Actor, DataServerEnrolment, DataServerPublicKey, DataServerState, EnrolmentError};
use sc_ids::sha256_token;
use sunnycloud_data_server::{DEFAULT_JOIN_CODE_TTL, JOIN_CODE_PREFIX, TOKEN_PREFIX};

use crate::enrolment::support::{Call, Env, Main, ROW_TEXT, audit_rows};

const ENROLLED: &str = "SELECT count(*) FROM data_servers WHERE state = 'enrolled'";

async fn row_text_contains(env: &Env, text: &str) -> i64 {
    let mut conn = env.db.admin().await;
    let count = sqlx::query_scalar(ROW_TEXT)
        .bind(text)
        .fetch_one(&mut conn)
        .await
        .expect("search rows");
    sqlx::Connection::close(conn)
        .await
        .expect("close admin connection");
    count
}

#[tokio::test]
async fn a_fresh_join_code_enrols_once_with_hashes_only_and_every_step_audited() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let added = main
        .enrolment
        .add(&Actor::Operator, "zxstation")
        .await
        .expect("add");
    let public = main.public_key();

    // Act
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), public.clone())
        .await
        .expect("join");
    let again = main.enrolment.join(added.join_code.expose(), public).await;

    // Assert
    let code = added.join_code.expose();
    assert!(code.starts_with(JOIN_CODE_PREFIX) && code.len() >= JOIN_CODE_PREFIX.len() + 43);
    assert!(enrolled.token.expose().starts_with(TOKEN_PREFIX));
    assert_eq!(enrolled.id, added.id);
    let expected_expiry = main
        .now()
        .checked_add(DEFAULT_JOIN_CODE_TTL)
        .expect("expiry");
    assert_eq!(added.join_code_expires_at, expected_expiry);
    assert!(matches!(again, Err(EnrolmentError::JoinRefused)));
    let hash_count = format!(
        "SELECT count(*) FROM data_servers WHERE token_hash = '\\x{}' AND join_code_hash IS NULL \
         AND epoch_at_enrol = 1794052800 AND replication_login IS NOT NULL",
        hex(sha256_token(enrolled.token.expose()).as_bytes())
    );
    assert_eq!(env.count(&hash_count).await, 1);
    assert_eq!(row_text_contains(&env, code).await, 0);
    assert_eq!(row_text_contains(&env, enrolled.token.expose()).await, 0);
    let listed = main.enrolment.list(&Actor::Operator).await.expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].state, DataServerState::Enrolled);
    assert_eq!(listed[0].enrolled_at, Some(main.now()));
    for action in ["data_server_added", "data_server_joined"] {
        assert_eq!(
            env.count(&audit_rows(action, added.id)).await,
            1,
            "{action}"
        );
    }
    assert_eq!(main.replication.calls(), vec![Call::Create(added.id)]);
    assert_eq!(main.metrics.join_refusals(), 1);
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn used_expired_revoked_and_wrong_codes_and_a_refused_key_get_one_answer_and_are_counted() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let operator = Actor::Operator;
    let used = main.enrolment.add(&operator, "used").await.expect("add");
    main.enrolment
        .join(used.join_code.expose(), main.public_key())
        .await
        .expect("first join");
    let revoked = main.enrolment.add(&operator, "revoked").await.expect("add");
    main.enrolment
        .revoke(&operator, revoked.id)
        .await
        .expect("revoke");
    let fresh = main.enrolment.add(&operator, "fresh").await.expect("add");
    let wrong = format!("{JOIN_CODE_PREFIX}{}", "A".repeat(43));
    let refused_key = DataServerPublicKey([0xFF; 1216]);
    let enrolled_before = env.count(ENROLLED).await;

    // Act
    let mut results = Vec::new();
    for code in [
        used.join_code.expose(),
        revoked.join_code.expose(),
        wrong.as_str(),
        "",
    ] {
        results.push(main.enrolment.join(code, main.public_key()).await);
    }
    results.push(
        main.enrolment
            .join(fresh.join_code.expose(), refused_key)
            .await,
    );
    let expired = main.enrolment.add(&operator, "expired").await.expect("add");
    main.clock
        .tick(DEFAULT_JOIN_CODE_TTL + Duration::from_micros(1));
    results.push(
        main.enrolment
            .join(expired.join_code.expose(), main.public_key())
            .await,
    );
    let fresh_after = main.enrolment.add(&operator, "on time").await.expect("add");
    main.clock
        .tick(DEFAULT_JOIN_CODE_TTL - Duration::from_secs(1));
    let on_time = main
        .enrolment
        .join(fresh_after.join_code.expose(), main.public_key())
        .await;

    // Assert
    for result in &results {
        assert!(
            matches!(result, Err(EnrolmentError::JoinRefused)),
            "{result:?}"
        );
    }
    assert!(on_time.is_ok(), "{on_time:?}");
    assert_eq!(env.count(ENROLLED).await, enrolled_before + 1);
    assert_eq!(main.metrics.join_refusals(), 6);
    assert_eq!(
        main.replication.calls(),
        vec![
            Call::Create(used.id),
            Call::Remove(revoked.id),
            Call::Create(fresh_after.id)
        ]
    );
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn a_failed_replication_login_leaves_the_code_waiting_and_usable() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");
    main.replication
        .fail_create
        .store(true, std::sync::atomic::Ordering::SeqCst);

    // Act
    let failed = main
        .enrolment
        .join(added.join_code.expose(), main.public_key())
        .await;
    main.replication
        .fail_create
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let retried = main
        .enrolment
        .join(added.join_code.expose(), main.public_key())
        .await;

    // Assert
    assert!(
        matches!(failed, Err(EnrolmentError::Unexpected(_))),
        "{failed:?}"
    );
    assert!(retried.is_ok(), "{retried:?}");
    assert_eq!(
        env.count(&audit_rows("data_server_joined", added.id)).await,
        1
    );
    assert_eq!(main.metrics.join_refusals(), 0);
    drop(main);
    env.finish().await;
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
