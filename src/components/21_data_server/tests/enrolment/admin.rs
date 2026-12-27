//! AC-7 and the list: only an admin session or the operator adds, lists, rotates and revokes; a user session, an
//! admin's device token and a user's device token are refused and change nothing. The list shows zero or more data
//! servers, revoked ones included, never a hash, a token or a key.

use contracts::{
    Actor, DataServerAuthenticator, DataServerEnrolment, DataServerState, EnrolmentError,
    Principal, PrincipalKind, Role,
};
use uuid::Uuid;

use crate::enrolment::support::{Env, Main};

fn caller(kind: PrincipalKind, role: Role) -> Actor {
    Actor::Admin(Principal {
        account_id: Uuid::new_v4(),
        kind,
        session_or_device_id: Uuid::new_v4(),
        role,
        label: String::new(),
    })
}

#[tokio::test]
async fn a_user_or_a_device_token_cannot_add_list_rotate_or_revoke_and_nothing_changes() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let added = main
        .enrolment
        .add(&Actor::Operator, "ds")
        .await
        .expect("add");
    let enrolled = main
        .enrolment
        .join(added.join_code.expose(), main.public_key())
        .await
        .expect("join");
    let before = env.count("SELECT count(*) FROM audit_log").await;
    let callers = [
        caller(PrincipalKind::Session, Role::User),
        caller(PrincipalKind::Device, Role::Admin),
        caller(PrincipalKind::Device, Role::User),
    ];

    for actor in &callers {
        // Act
        let results = [
            main.enrolment.add(actor, "intruder").await.map(|_| ()),
            main.enrolment.list(actor).await.map(|_| ()),
            main.enrolment.rotate(actor, enrolled.id).await,
            main.enrolment.revoke(actor, enrolled.id).await,
        ];

        // Assert
        for result in results {
            assert!(
                matches!(result, Err(EnrolmentError::Forbidden)),
                "{actor:?}: {result:?}"
            );
        }
    }
    assert_eq!(env.count("SELECT count(*) FROM data_servers").await, 1);
    assert_eq!(
        env.count("SELECT count(*) FROM data_servers WHERE state = 'enrolled' AND rotation_requested_at IS NULL")
            .await,
        1
    );
    assert_eq!(env.count("SELECT count(*) FROM audit_log").await, before);
    assert!(
        main.auth
            .authenticate(enrolled.token.expose())
            .await
            .is_ok()
    );
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn the_admin_lists_zero_or_more_data_servers_revoked_included() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let admin = caller(PrincipalKind::Session, Role::Admin);
    let empty = main.enrolment.list(&admin).await.expect("empty list");
    let waiting = main.enrolment.add(&admin, "waiting").await.expect("add");
    let enrolled = main.enrolment.add(&admin, "enrolled").await.expect("add");
    main.enrolment
        .join(enrolled.join_code.expose(), main.public_key())
        .await
        .expect("join");
    let revoked = main.enrolment.add(&admin, "revoked").await.expect("add");
    main.enrolment
        .revoke(&admin, revoked.id)
        .await
        .expect("revoke");
    env.db
        .admin_exec(&format!(
            "UPDATE data_servers SET bundle_version = 3, confirmed_bundle_version = 2, \
             confirmed_key_ids = '{{1,2}}' WHERE id = '{}'",
            enrolled.id
        ))
        .await;

    // Act
    let listed = main.enrolment.list(&admin).await.expect("list");

    // Assert
    assert!(empty.is_empty());
    let states: Vec<_> = listed.iter().map(|view| (view.id, view.state)).collect();
    assert_eq!(states.len(), 3);
    assert!(states.contains(&(waiting.id, DataServerState::WaitingForJoin)));
    assert!(states.contains(&(enrolled.id, DataServerState::Enrolled)));
    assert!(states.contains(&(revoked.id, DataServerState::Revoked)));
    let view = listed
        .iter()
        .find(|view| view.id == enrolled.id)
        .expect("enrolled");
    assert_eq!(view.bundle_version, Some(2));
    assert_eq!(view.confirmed_key_ids, vec![1, 2]);
    assert_eq!(view.name, "enrolled");
    assert_eq!(view.added_at, main.now());
    drop(main);
    env.finish().await;
}

#[tokio::test]
async fn an_empty_or_too_long_name_is_refused_as_invalid_and_adds_nothing() {
    // Arrange
    let env = Env::new().await;
    let main = Main::new(&env);
    let too_long = "n".repeat(101);

    // Act
    let empty = main.enrolment.add(&Actor::Operator, "   ").await;
    let long = main.enrolment.add(&Actor::Operator, &too_long).await;
    let listed = main.enrolment.list(&Actor::Operator).await.expect("list");

    // Assert
    assert!(
        matches!(empty, Err(EnrolmentError::InvalidName)),
        "{empty:?}"
    );
    assert!(matches!(long, Err(EnrolmentError::InvalidName)), "{long:?}");
    assert!(listed.is_empty());
    drop(main);
    env.finish().await;
}
