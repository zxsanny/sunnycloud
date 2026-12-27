//! AC-4 to AC-6: whom the token of a lent computer lets in. A refusal and "removed" are different answers: only the
//! second one may ever make a computer erase its copies.

use contracts::{
    AccountLifecycleHook, StorageLending, StorageMachineAuthError, StorageMachineAuthenticator,
    StorageMachineIdentity,
};
use sc_ids::{TokenKind, new_token};

use crate::lending::support::{Env, Lending, set_state};

fn refused(result: &Result<StorageMachineIdentity, StorageMachineAuthError>) -> bool {
    matches!(result, Err(StorageMachineAuthError::Forbidden))
}

#[tokio::test]
async fn a_joined_computer_is_let_in_and_its_contact_is_recorded() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let machine = lending.joined(&person, "nas").await;
    let foreign = new_token(TokenKind::DataServerToken).expect("rng");

    // Act
    let identity = lending.auth.authenticate(machine.token.expose()).await;
    let data_server = lending.auth.authenticate(foreign.expose()).await;
    let missing = lending.auth.authenticate("").await;

    // Assert
    let expected = StorageMachineIdentity {
        id: machine.id,
        removed: false,
    };
    assert_eq!(identity.expect("let in"), expected);
    assert!(refused(&data_server) && refused(&missing));
    let own = lending.port.own(&person).await.expect("own");
    assert!(own.machines[0].last_contact_at.is_some());
    drop(lending);
    env.finish().await;
}

#[tokio::test]
async fn a_disabled_owner_is_refused_and_an_erased_one_makes_the_computer_removed() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let machine = lending.joined(&person, "nas").await;
    let token = machine.token.expose();

    // Act
    set_state(&env, person.account_id, "disabled").await;
    let disabled = lending.auth.authenticate(token).await;
    set_state(&env, person.account_id, "deleting").await;
    let deleting = lending.auth.authenticate(token).await;
    lending
        .port
        .erase_batch(person.account_id, 10)
        .await
        .expect("erase");
    env.db
        .admin_exec(&format!(
            "DELETE FROM accounts WHERE id = '{}'",
            person.account_id
        ))
        .await;
    let erased = lending.auth.authenticate(token).await;

    // Assert
    assert!(refused(&disabled) && refused(&deleting));
    assert!(erased.expect("known").removed);
    drop(lending);
    env.finish().await;
}

#[tokio::test]
async fn after_a_restore_a_joined_computer_must_join_again_and_a_removed_one_stays_removed() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let kept = lending.joined(&person, "kept").await;
    let gone = lending.joined(&person, "gone").await;
    lending
        .port
        .remove_own(&person, gone.id)
        .await
        .expect("remove");

    // Act
    env.epoch.restore();
    let old = lending.auth.authenticate(kept.token.expose()).await;
    let removed = lending.auth.authenticate(gone.token.expose()).await;
    let new = lending.joined(&person, "kept again").await;
    let rejoined = lending.auth.authenticate(new.token.expose()).await;

    // Assert
    assert!(refused(&old));
    assert!(removed.expect("known").removed);
    assert!(!rejoined.expect("let in").removed);
    let own = lending.port.own(&person).await.expect("own");
    let needs: Vec<_> = own
        .machines
        .iter()
        .filter(|view| view.needs_new_join)
        .map(|view| view.id)
        .collect();
    assert_eq!(needs, vec![kept.id]);
    drop(lending);
    env.finish().await;
}
