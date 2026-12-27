//! AC-2: the data-model constraints hold. Each fixture insert that breaks a rule fails with the SQLSTATE and
//! the constraint of that rule, as the schema owner (who bypasses row-level security, so only the constraint
//! can refuse the row).

use crate::support;

use support::fixtures::{self, violation};
use support::{Harness, START};
use uuid::Uuid;

const UNIQUE: &str = "23505";
const CHECK: &str = "23514";

fn expected(code: &str, constraint: &str) -> (String, String) {
    (code.to_owned(), constraint.to_owned())
}

/// One account, one connection, thirteen inserts that each break (or, for the last row, keep) one rule. Every row
/// of the old per-rule tests is a step here, named in its assert message: `second_identity_with_the_same_provider_user_is_refused`,
/// `second_session_with_the_same_token_hash_is_refused`, `second_session_with_the_same_refresh_hash_is_refused`,
/// `second_device_token_with_the_same_token_hash_is_refused`,
/// `second_device_grant_with_the_same_device_code_hash_is_refused`,
/// `second_pending_grant_with_the_same_user_code_is_refused`, `second_open_setup_token_is_refused`,
/// `setup_row_granting_user_role_is_refused`, `setup_row_with_a_target_account_is_refused`,
/// `setup_row_with_a_creator_is_refused`, `relative_return_to_without_a_leading_slash_is_refused`,
/// `protocol_relative_return_to_is_refused`, `oauth_state_without_code_challenge_is_accepted`. Each step uses its own
/// token, code and state values, so no row depends on another; the open setup token is inserted after the
/// setup-row checks, which refuse before any unique index is consulted.
#[tokio::test]
async fn every_data_model_constraint_refuses_the_row_that_breaks_it() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let account = Uuid::new_v4();
    let at = START.as_unix_micros();
    fixtures::account(&mut conn, account, at).await;

    // Act
    fixtures::identity(&mut conn, account, "u1", at)
        .await
        .expect("first identity");
    let identity = fixtures::identity(&mut conn, account, "u1", at).await;

    fixtures::session(&mut conn, account, "t", "r1", at)
        .await
        .expect("first session");
    let session_token = fixtures::session(&mut conn, account, "t", "r2", at).await;

    fixtures::session(&mut conn, account, "t1", "r", at)
        .await
        .expect("first session");
    let session_refresh = fixtures::session(&mut conn, account, "t2", "r", at).await;

    fixtures::device_token(&mut conn, account, "d", at)
        .await
        .expect("first device token");
    let device_token = fixtures::device_token(&mut conn, account, "d", at).await;

    fixtures::device_grant(&mut conn, None, "dc", "AAAA-1111", "pending", at)
        .await
        .expect("first grant");
    let grant_device_code =
        fixtures::device_grant(&mut conn, None, "dc", "BBBB-2222", "pending", at).await;

    fixtures::device_grant(&mut conn, None, "dc1", "CCCC-3333", "pending", at)
        .await
        .expect("first grant");
    let grant_user_code =
        fixtures::device_grant(&mut conn, None, "dc2", "CCCC-3333", "pending", at).await;

    let setup_user_role =
        fixtures::invite(&mut conn, "setup", "s-role", "user", None, None, at).await;
    let setup_target = fixtures::invite(
        &mut conn,
        "setup",
        "s-target",
        "admin",
        Some(account),
        None,
        at,
    )
    .await;
    let setup_creator = fixtures::invite(
        &mut conn,
        "setup",
        "s-creator",
        "admin",
        None,
        Some(account),
        at,
    )
    .await;

    fixtures::invite(&mut conn, "setup", "s1", "admin", None, None, at)
        .await
        .expect("first setup token");
    let second_setup = fixtures::invite(&mut conn, "setup", "s2", "admin", None, None, at).await;

    let relative_return = fixtures::oauth_state(&mut conn, "st-relative", "maps", at).await;
    let protocol_relative =
        fixtures::oauth_state(&mut conn, "st-protocol", "//evil.test/x", at).await;
    let without_challenge = fixtures::oauth_state(&mut conn, "st-ok", "/maps", at).await;

    // Assert
    assert_eq!(
        violation(identity),
        expected(UNIQUE, "identities_provider_provider_user_id_key"),
        "second_identity_with_the_same_provider_user_is_refused"
    );
    assert_eq!(
        violation(session_token),
        expected(UNIQUE, "sessions_token_hash_key"),
        "second_session_with_the_same_token_hash_is_refused"
    );
    assert_eq!(
        violation(session_refresh),
        expected(UNIQUE, "sessions_refresh_hash_key"),
        "second_session_with_the_same_refresh_hash_is_refused"
    );
    assert_eq!(
        violation(device_token),
        expected(UNIQUE, "device_tokens_token_hash_key"),
        "second_device_token_with_the_same_token_hash_is_refused"
    );
    assert_eq!(
        violation(grant_device_code),
        expected(UNIQUE, "device_grants_device_code_hash_key"),
        "second_device_grant_with_the_same_device_code_hash_is_refused"
    );
    assert_eq!(
        violation(grant_user_code),
        expected(UNIQUE, "device_grants_user_code_key"),
        "second_pending_grant_with_the_same_user_code_is_refused"
    );
    assert_eq!(
        violation(second_setup),
        expected(UNIQUE, "invites_open_setup_key"),
        "second_open_setup_token_is_refused"
    );
    assert_eq!(
        violation(setup_user_role),
        expected(CHECK, "invites_setup_role_check"),
        "setup_row_granting_user_role_is_refused"
    );
    assert_eq!(
        violation(setup_target),
        expected(CHECK, "invites_target_account_id_check"),
        "setup_row_with_a_target_account_is_refused"
    );
    assert_eq!(
        violation(setup_creator),
        expected(CHECK, "invites_created_by_check"),
        "setup_row_with_a_creator_is_refused"
    );
    assert_eq!(
        violation(relative_return),
        expected(CHECK, "oauth_states_return_to_check"),
        "relative_return_to_without_a_leading_slash_is_refused"
    );
    assert_eq!(
        violation(protocol_relative),
        expected(CHECK, "oauth_states_return_to_check"),
        "protocol_relative_return_to_is_refused"
    );
    assert!(
        without_challenge.is_ok(),
        "oauth_state_without_code_challenge_is_accepted: {without_challenge:?}"
    );
    drop(conn);
    harness.finish().await;
}
