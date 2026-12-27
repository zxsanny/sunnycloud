//! AZ-4824: the server asks the sign-in provider whether a person's sign-in is still valid. A refusal ends their
//! credentials and leaves the account; anything else ends nothing. Real PostgreSQL and master keyring, manual clock,
//! the in-process provider as `oidc` (checked) and `github` (never checked).

use crate::support;

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    AccountAdmin, AccountState, ClientKind, OperatorIdentityOps, SignInCheck, SignInError,
};
use sc_clock::{Clock, Timestamp};
use sc_db::Scope;
use sunnycloud_identity::IdentityInvites;
use support::accounts::{accounts, owned_rows, revoke_reasons, revoked, state_of};
use support::auth::FAR_FUTURE;
use support::checked::{INTERVAL, checked_world, checks, grant, live_sessions};
use support::sign_in::{
    CHALLENGE, CLIENT_IP, GITHUB, HOST, OIDC, VERIFIER, begin_request, params, world_with,
};
use support::{START, audit, fixtures};
use tokio::sync::Semaphore;
use uuid::Uuid;

const RETRY: Duration = Duration::from_secs(15 * 60);
const ANNA: &str = "anna";
/// GitHub user ids are numbers.
const ANNAS_GITHUB: &str = "1001";

#[tokio::test]
async fn a_refusal_ends_every_credential_and_leaves_the_account() {
    // Arrange: the only admin, with a web session, a desktop, an approved desktop not collected and a phone code.
    let mut w = checked_world().await;
    let anna = w.person(ANNA).await;
    let bob = w.person("bob").await;
    let at = START.as_unix_micros();
    let conn = &mut w.world.conn;
    sqlx::query("UPDATE accounts SET role = 'admin' WHERE id = $1")
        .bind(anna)
        .execute(&mut *conn)
        .await
        .expect("make admin");
    fixtures::named_device(conn, anna, "annas-laptop", "laptop", at).await;
    fixtures::device_grant(
        conn,
        Some(anna),
        "annas-grant",
        "U1",
        "approved",
        FAR_FUTURE,
    )
    .await
    .expect("grant");
    let code = w
        .world
        .mobile_code(ClientKind::Android, ANNA, CHALLENGE)
        .await;

    // Act: one moment before the check is due, then when it is; only Anna is gone at the provider.
    w.later(INTERVAL - Duration::from_secs(1));
    let early = w.check().await;
    w.world.idp.forget_refresh_tokens_of(ANNA);
    w.later(Duration::from_secs(1));
    let asked = w.check().await;

    // Assert
    assert_eq!((early, asked), (0, 2));
    let conn = &mut w.world.conn;
    assert_eq!(revoked(conn, anna).await, (1, 1));
    assert_eq!(live_sessions(conn, anna).await, 0);
    assert_eq!(revoke_reasons(conn, anna).await, ["provider_refused"]);
    assert_eq!(state_of(conn, anna).await, "active");
    let open: i64 =
        sqlx::query_scalar("SELECT count(*) FROM device_grants WHERE status = 'approved'")
            .fetch_one(&mut *conn)
            .await
            .expect("open grants");
    assert_eq!(open, 0);
    let events = audit::of(conn, "session_revoked").await;
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].subject_id, events[0].actor_account_id),
        (Some(anna), None)
    );
    assert_eq!(revoked(conn, bob).await, (0, 0));
    assert_eq!(
        grant(conn, anna).await,
        Some(("refused".to_owned(), None, true))
    );
    let refused_at = w.world.harness.clock.now_utc();
    assert_eq!(w.listed(anna).await, SignInCheck::Refused(refused_at));
    assert_eq!(w.listed(bob).await, SignInCheck::Confirmed(refused_at));
    let exchanged = w
        .world
        .service
        .exchange_mobile_code(&code, VERIFIER, CLIENT_IP)
        .await;
    assert!(
        matches!(exchanged, Err(SignInError::InvalidCode)),
        "{exchanged:?}"
    );
    w.finish().await;
}

#[tokio::test]
async fn an_answer_other_than_a_refusal_ends_nothing_and_is_asked_again() {
    for (status, code) in [
        (500, "server_error"),
        (401, "invalid_client"),
        (400, "interaction_required"),
    ] {
        // Arrange
        let mut w = checked_world().await;
        let anna = w.person(ANNA).await;
        w.world
            .idp
            .behave(|idp| idp.refresh_error = Some((status, code)));
        w.later(INTERVAL);

        // Act
        let first = w.check().await;
        let at_once = w.check().await;
        w.later(RETRY);
        let retried = w.check().await;

        // Assert
        assert_eq!((first, at_once, retried), (1, 0, 1), "{code}");
        assert_eq!(live_sessions(&mut w.world.conn, anna).await, 1, "{code}");
        w.finish().await;
    }
}

#[tokio::test]
async fn a_provider_that_does_not_answer_is_asked_once_per_cycle() {
    // Arrange
    let mut w = checked_world().await;
    let people = [w.person(ANNA).await, w.person("bob").await];
    w.world.idp.behave(|idp| idp.stall_token_endpoint = true);
    w.later(INTERVAL);

    // Act
    let asked = w.check().await;

    // Assert
    assert_eq!(asked, 1);
    for person in people {
        assert_eq!(live_sessions(&mut w.world.conn, person).await, 1);
    }
    w.finish().await;
}

#[tokio::test]
async fn a_refused_person_gets_in_through_no_other_sign_in_until_the_refusal_is_lifted() {
    for lifted_by_admin in [false, true] {
        // Arrange: Anna also linked GitHub; the company's provider refuses her.
        let mut w = checked_world().await;
        let anna = w.person(ANNA).await;
        let at = START.as_unix_micros();
        fixtures::identity_at(&mut w.world.conn, anna, GITHUB, ANNAS_GITHUB, at).await;
        w.sign_in(GITHUB, ANNAS_GITHUB)
            .await
            .expect("GitHub before the refusal");
        w.world.idp.forget_refresh_tokens();
        w.later(INTERVAL);
        w.check().await;

        // Act
        let refused = w.sign_in(GITHUB, ANNAS_GITHUB).await;
        let live = live_sessions(&mut w.world.conn, anna).await;
        if lifted_by_admin {
            let admin = accounts(&w.world.harness);
            w.world
                .harness
                .api
                .run(Scope::Account(anna), async |tx| {
                    admin.set_state(tx, anna, AccountState::Active).await
                })
                .await
                .expect("reactivate");
        } else {
            w.sign_in(OIDC, ANNA)
                .await
                .expect("the provider accepts Anna again");
        }
        let again = w.sign_in(GITHUB, ANNAS_GITHUB).await;

        // Assert
        assert!(
            matches!(refused, Err(SignInError::ProviderRefused)),
            "{refused:?}"
        );
        assert_eq!(live, 0);
        assert!(again.is_ok(), "{again:?}");
        w.finish().await;
    }
}

#[tokio::test]
async fn a_refusal_of_an_old_token_does_not_touch_a_newer_sign_in() {
    // Arrange: the check has asked about the old token and waits for the answer.
    let mut w = checked_world().await;
    let anna = w.person(ANNA).await;
    let gate = Arc::new(Semaphore::new(0));
    w.world.idp.behave(|idp| {
        idp.refresh_gate = Some(gate.clone());
        idp.refresh_error = Some((400, "invalid_grant"));
    });
    w.later(INTERVAL);
    let before = w.refreshes();

    // Act: Anna signs in again before the refusal arrives.
    let signs_in = async {
        while w.refreshes() == before {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let outcome = w.sign_in(OIDC, ANNA).await;
        gate.add_permits(1);
        outcome
    };
    let (asked, outcome) = tokio::join!(w.check(), signs_in);

    // Assert
    assert_eq!(asked, 1);
    outcome.expect("sign-in during the check");
    assert_eq!(live_sessions(&mut w.world.conn, anna).await, 2);
    let state = grant(&mut w.world.conn, anna).await.expect("grant").0;
    assert_eq!(state, "active");
    w.finish().await;
}

#[tokio::test]
async fn two_cycles_at_once_ask_about_a_person_once() {
    // Arrange
    let mut w = checked_world().await;
    w.person(ANNA).await;
    w.later(INTERVAL);

    // Act
    let (one, two) = tokio::join!(w.check(), w.check());

    // Assert
    assert_eq!(one + two, 1);
    w.finish().await;
}

#[tokio::test]
async fn a_replaced_token_is_kept_sealed_and_used_next_time() {
    // Arrange
    let mut w = checked_world().await;
    let anna = w.person(ANNA).await;
    w.world.idp.behave(|idp| idp.rotate_refresh_tokens = true);
    let first = grant(&mut w.world.conn, anna)
        .await
        .expect("grant")
        .1
        .expect("token");

    // Act: the second check would be refused with the first token.
    for _ in 0..2 {
        w.later(INTERVAL);
        assert_eq!(w.check().await, 1);
    }

    // Assert
    let (state, sealed, confirmed) = grant(&mut w.world.conn, anna).await.expect("grant");
    let sealed = sealed.expect("token");
    assert_eq!((state.as_str(), confirmed), ("active", true));
    assert_ne!(sealed, first);
    for live in w.world.idp.live_refresh_tokens() {
        assert!(
            !sealed
                .windows(live.len())
                .any(|part| part == live.as_bytes())
        );
    }
    assert_eq!(live_sessions(&mut w.world.conn, anna).await, 1);
    w.finish().await;
}

#[tokio::test]
async fn a_token_of_another_client_or_one_that_does_not_open_leaves_the_person_signed_in_unchecked()
{
    for damaged in [false, true] {
        // Arrange
        let mut w = checked_world().await;
        let anna = w.person(ANNA).await;
        w.world.idp.forget_refresh_tokens();
        if damaged {
            sqlx::query(
                "UPDATE provider_sign_in_grants SET sealed_refresh_token = \
                 set_byte(sealed_refresh_token, 40, get_byte(sealed_refresh_token, 40) # 255)",
            )
            .execute(&mut w.world.conn)
            .await
            .expect("damage the token");
        } else {
            let mut config = w.world.harness.config.clone();
            for provider in &mut config.providers {
                provider.client_id = "another-client".to_owned();
            }
            w.checks = checks(&w.world, &config, &w.keyring);
        }
        w.later(INTERVAL);
        let before = w.refreshes();

        // Act
        w.check().await;

        // Assert
        assert_eq!(w.refreshes(), before, "the provider was not asked");
        assert_eq!(live_sessions(&mut w.world.conn, anna).await, 1);
        let (state, _, confirmed) = grant(&mut w.world.conn, anna).await.expect("grant");
        assert_eq!((state.as_str(), confirmed), ("active", false));
        w.finish().await;
    }
}

#[tokio::test]
async fn erasing_an_account_and_an_admin_reset_remove_the_stored_token() {
    // Arrange
    let mut w = checked_world().await;
    let erased = w.person(ANNA).await;
    let reset = w.person("bob").await;
    let admin = accounts(&w.world.harness);
    let invites = IdentityInvites::new(
        w.world.harness.api.clone(),
        w.world.harness.clock.clone(),
        &w.world.harness.config,
        w.world.harness.audit(),
    );
    sqlx::query("UPDATE accounts SET role = 'admin' WHERE id = $1")
        .bind(reset)
        .execute(&mut w.world.conn)
        .await
        .expect("make admin");

    // Act
    w.world
        .harness
        .api
        .run(Scope::Account(erased), async |tx| {
            admin.begin_deletion(tx, erased).await?;
            admin.finalize_deletion(tx, erased).await
        })
        .await
        .expect("erase");
    invites.reset_admin(reset).await.expect("admin reset");
    drop((admin, invites));

    // Assert
    assert_eq!(owned_rows(&mut w.world.conn, erased).await, [0; 6]);
    assert_eq!(grant(&mut w.world.conn, erased).await, None);
    assert_eq!(grant(&mut w.world.conn, reset).await, None);
    w.finish().await;
}

#[tokio::test]
async fn a_provider_that_is_not_google_is_asked_for_a_lasting_token_only_when_the_operator_says_so()
{
    for (setting, offline) in [(None, false), (Some(false), false), (Some(true), true)] {
        // Arrange
        let world = world_with(|config| config.oidc_sign_in_check = setting).await;

        // Act
        let (url, _) = world.begin(OIDC).await;

        // Assert
        assert_eq!(url.contains("offline_access"), offline, "{url}");
        world.finish().await;
    }
}

#[tokio::test]
async fn a_refused_person_gets_no_phone_sign_in_through_another_provider() {
    // Arrange
    let mut w = checked_world().await;
    let anna = w.person(ANNA).await;
    let at = START.as_unix_micros();
    fixtures::identity_at(&mut w.world.conn, anna, GITHUB, ANNAS_GITHUB, at).await;
    w.world.idp.forget_refresh_tokens();
    w.later(INTERVAL);
    w.check().await;
    let mut request = begin_request(GITHUB, "/files");
    request.client_kind = ClientKind::Android;
    request.code_challenge = Some(CHALLENGE.to_owned());
    let begun = w.world.service.begin(request).await.expect("begin");
    let callback = params(w.world.idp.authorize(&begun.url, ANNAS_GITHUB));

    // Act
    let outcome = w
        .world
        .service
        .complete(GITHUB, callback, &begun.browser_binding, HOST, CLIENT_IP)
        .await;

    // Assert
    assert!(
        matches!(outcome, Err(SignInError::ProviderRefused)),
        "{outcome:?}"
    );
    w.finish().await;
}

/// The token moves to the current master key without a new sign-in, and a scope of another account does not see it.
#[tokio::test]
async fn a_confirmed_token_is_sealed_anew_and_stays_inside_its_account() {
    // Arrange
    let mut w = checked_world().await;
    let anna = w.person(ANNA).await;
    let bob = w.person("bob").await;
    let first = grant(&mut w.world.conn, anna).await.expect("grant").1;
    w.later(INTERVAL);

    // Act
    w.check().await;
    let seen: Vec<Uuid> = w
        .world
        .harness
        .api
        .run(Scope::Account(bob), async |tx| {
            sqlx::query_scalar("SELECT account_id FROM provider_sign_in_grants")
                .fetch_all(tx.conn())
                .await
        })
        .await
        .expect("scoped read");

    // Assert
    let (state, sealed, _) = grant(&mut w.world.conn, anna).await.expect("grant");
    assert_eq!(state, "active");
    assert_ne!(sealed, first);
    assert_eq!(seen, [bob]);
    w.finish().await;
}

#[tokio::test]
async fn of_several_sign_ins_the_oldest_confirmation_is_listed_and_a_refusal_wins() {
    // Arrange: a second checked sign-in of the same person, confirmed one second earlier.
    let mut w = checked_world().await;
    let anna = w.person(ANNA).await;
    let at = START.as_unix_micros();
    fixtures::identity_at(&mut w.world.conn, anna, OIDC, "annas-second", at).await;
    sqlx::query(
        "INSERT INTO provider_sign_in_grants (identity_id, account_id, issuer, client_id, state, \
         sealed_refresh_token, master_key_id, confirmed_at, next_check_at) \
         SELECT i.id, g.account_id, g.issuer, g.client_id, g.state, g.sealed_refresh_token, g.master_key_id, \
         g.confirmed_at - interval '1 second', g.next_check_at \
         FROM provider_sign_in_grants g JOIN identities i ON i.account_id = g.account_id AND i.id <> g.identity_id",
    )
    .execute(&mut w.world.conn)
    .await
    .expect("second grant");

    // Act
    let confirmed = w.listed(anna).await;
    sqlx::query(
        "UPDATE provider_sign_in_grants SET state = 'refused', sealed_refresh_token = NULL, master_key_id = NULL, \
         refused_at = confirmed_at WHERE confirmed_at = (SELECT max(confirmed_at) FROM provider_sign_in_grants)",
    )
    .execute(&mut w.world.conn)
    .await
    .expect("refuse one");
    let refused = w.listed(anna).await;

    // Assert
    let earlier = Timestamp::from_unix_micros(at - 1_000_000);
    assert_eq!(confirmed, SignInCheck::Confirmed(earlier));
    assert_eq!(refused, SignInCheck::Refused(START));
    w.finish().await;
}
