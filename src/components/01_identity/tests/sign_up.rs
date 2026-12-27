//! Open sign-up (AZ-4709, AC-23 as rewritten 2026-12-19): an identity that comes without a token gets a `user`
//! account with the sign-up quota while at least one and fewer than `sign_up_account_limit` accounts exist; on an
//! empty database, at the cap, with the limit 0, or with an email off the allowlist it creates nothing.

use crate::support;

use contracts::{SignInError, SignInOutcome};
use support::registration::{INVITE, Rig, sign_in};
use support::sign_in::OIDC;
use uuid::Uuid;

const POOL: u32 = 5;
/// `sign_up_quota` of the key table.
const SIGN_UP_QUOTA: i64 = 5 << 30;
const LISTED: &str = "listed@example.test";

async fn open(limit: u64) -> Rig {
    Rig::new(
        POOL,
        |config| config.sign_up_account_limit = limit,
        Vec::new(),
    )
    .await
}

async fn quota_limit(rig: &mut Rig, account: Uuid) -> Option<i64> {
    sqlx::query_scalar("SELECT limit_bytes FROM quota WHERE account_id = $1")
        .bind(account)
        .fetch_one(&mut rig.world.conn)
        .await
        .expect("read the quota row")
}

fn invitation_required(result: &Result<SignInOutcome, SignInError>) -> bool {
    matches!(result, Err(SignInError::InvitationRequired))
}

#[tokio::test]
async fn a_new_identity_without_a_token_gets_a_user_account_with_the_sign_up_quota() {
    // Arrange
    let mut rig = open(3).await;
    rig.world.known_identity(OIDC, "first-admin").await;

    // Act
    let outcome = sign_in(&rig.world, OIDC, "stranger", None, |_| {}).await;

    // Assert
    assert!(
        matches!(outcome, Ok(SignInOutcome::Session { .. })),
        "expected a session, got {outcome:?}"
    );
    let (account, role, _) = rig
        .account_of(OIDC, "stranger")
        .await
        .expect("the identity has an account");
    assert_eq!(role, "user");
    assert_eq!(rig.hook_rows_of(account).await, (1, 1, 1));
    assert_eq!(quota_limit(&mut rig, account).await, Some(SIGN_UP_QUOTA));
    rig.finish().await;
}

#[tokio::test]
async fn on_an_empty_database_a_sign_in_without_a_token_creates_nothing() {
    // Arrange
    let mut rig = open(3).await;

    // Act
    let outcome = sign_in(&rig.world, OIDC, "stranger", None, |_| {}).await;

    // Assert
    assert!(invitation_required(&outcome), "got {outcome:?}");
    assert_eq!(rig.world.counts().await.accounts, 0);
    rig.finish().await;
}

#[tokio::test]
async fn at_the_cap_sign_up_creates_nothing_and_an_invite_still_creates_an_account() {
    // Arrange
    let mut rig = open(2).await;
    rig.world.known_identity(OIDC, "first-admin").await;
    rig.world.known_identity(OIDC, "second").await;
    rig.member_invite(INVITE).await;

    // Act
    let uninvited = sign_in(&rig.world, OIDC, "stranger", None, |_| {}).await;
    let invited = sign_in(&rig.world, OIDC, "friend", Some(INVITE), |_| {}).await;

    // Assert
    assert!(invitation_required(&uninvited), "got {uninvited:?}");
    assert!(rig.account_of(OIDC, "stranger").await.is_none());
    assert!(
        matches!(invited, Ok(SignInOutcome::Session { .. })),
        "got {invited:?}"
    );
    assert_eq!(rig.world.counts().await.accounts, 3);
    rig.finish().await;
}

#[tokio::test]
async fn with_the_limit_zero_the_server_is_invite_only() {
    // Arrange
    let mut rig = open(0).await;
    rig.world.known_identity(OIDC, "first-admin").await;

    // Act
    let outcome = sign_in(&rig.world, OIDC, "stranger", None, |_| {}).await;

    // Assert
    assert!(invitation_required(&outcome), "got {outcome:?}");
    assert_eq!(rig.world.counts().await.accounts, 1);
    rig.finish().await;
}

#[tokio::test]
async fn with_an_allowlist_only_a_verified_listed_address_signs_up() {
    // Arrange
    let mut rig = Rig::new(
        POOL,
        |config| {
            config.sign_up_account_limit = 10;
            config.email_allowlist = vec![LISTED.to_owned()];
        },
        Vec::new(),
    )
    .await;
    rig.world.known_identity(OIDC, "first-admin").await;

    // Act
    let unlisted = sign_in(&rig.world, OIDC, "stranger", None, |grant| {
        grant.email = Some(("other@example.test".to_owned(), true));
    })
    .await;
    let listed = sign_in(&rig.world, OIDC, "friend", None, |grant| {
        grant.email = Some((LISTED.to_owned(), true));
    })
    .await;

    // Assert
    assert!(invitation_required(&unlisted), "got {unlisted:?}");
    assert!(
        matches!(listed, Ok(SignInOutcome::Session { .. })),
        "got {listed:?}"
    );
    assert_eq!(rig.world.counts().await.accounts, 2);
    rig.finish().await;
}
