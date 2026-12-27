//! AC-2 and AC-3: who may lend, and that a person reaches their own computers only.

use contracts::{
    AccountLifecycleHook, Actor, LendingError, Principal, PrincipalKind, Role, StorageLending,
    StorageMachineState,
};
use sunnycloud_data_server::MAX_MACHINES_PER_PERSON;
use uuid::Uuid;

use crate::lending::support::{Env, Lending, admin};

#[tokio::test]
async fn a_self_signed_up_person_lends_only_after_an_administrator_allows_it() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, true).await;

    // Act
    let before = lending.port.add(&person, "nas").await;
    lending
        .port
        .allow(&admin(), person.account_id, true)
        .await
        .expect("allow");
    let allowed = lending.port.allowed(&admin()).await.expect("allowed");
    let after = lending.port.add(&person, "nas").await;
    lending
        .port
        .allow(&admin(), person.account_id, false)
        .await
        .expect("stop");
    let stopped = lending.port.add(&person, "second").await;
    let own = lending.port.own(&person).await.expect("own");
    let unknown = lending.port.allow(&admin(), Uuid::new_v4(), true).await;

    // Assert
    assert!(matches!(before, Err(LendingError::Forbidden)));
    assert_eq!(allowed, vec![person.account_id]);
    assert!(after.is_ok());
    assert!(matches!(stopped, Err(LendingError::Forbidden)));
    assert!(!own.may_lend);
    assert_eq!(own.machines.len(), 1);
    assert!(matches!(unknown, Err(LendingError::NotFound)));
    drop(lending);
    env.finish().await;
}

#[tokio::test]
async fn another_persons_computer_is_not_found_and_an_administrator_reaches_all() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let owner = lending.person(&env, false).await;
    let other = lending.person(&env, false).await;
    let machine = lending.joined(&owner, "nas").await;
    let not_admin = Actor::Admin(other.clone());

    // Act
    let foreign = lending.port.remove_own(&other, machine.id).await;
    let others_list = lending.port.own(&other).await.expect("own");
    let as_user = lending.port.remove(&not_admin, machine.id).await;
    let list_as_user = lending.port.all(&not_admin).await;
    let all = lending.port.all(&admin()).await.expect("all");
    let removed = lending.port.remove(&admin(), machine.id).await;
    let again = lending.port.remove(&admin(), machine.id).await;

    // Assert
    assert!(matches!(foreign, Err(LendingError::NotFound)));
    assert!(others_list.machines.is_empty());
    assert!(matches!(as_user, Err(LendingError::Forbidden)));
    assert!(matches!(list_as_user, Err(LendingError::Forbidden)));
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].account_id, owner.account_id);
    assert!(removed.is_ok());
    assert!(matches!(again, Err(LendingError::NotFound)));
    let own = lending.port.own(&owner).await.expect("own");
    assert_eq!(own.machines[0].state, StorageMachineState::Removed);
    drop(lending);
    env.finish().await;
}

#[tokio::test]
async fn a_device_token_a_bad_name_and_one_computer_too_many_are_refused() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let device = Principal {
        kind: PrincipalKind::Device,
        role: Role::Admin,
        ..person.clone()
    };

    // Act
    let by_device = lending.port.add(&device, "nas").await;
    let unnamed = lending.port.add(&person, "  ").await;
    let long = lending.port.add(&person, &"n".repeat(101)).await;
    for index in 0..MAX_MACHINES_PER_PERSON {
        lending
            .port
            .add(&person, &format!("nas {index}"))
            .await
            .expect("add");
    }
    let too_many = lending.port.add(&person, "one more").await;

    // Assert
    assert!(matches!(by_device, Err(LendingError::Forbidden)));
    assert!(matches!(unnamed, Err(LendingError::InvalidName)));
    assert!(matches!(long, Err(LendingError::InvalidName)));
    assert!(matches!(too_many, Err(LendingError::TooMany)));
    drop(lending);
    env.finish().await;
}

#[tokio::test]
async fn erasing_an_account_removes_its_computers_and_deletes_the_waiting_ones() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let bystander = lending.person(&env, false).await;
    let machine = lending.joined(&person, "nas").await;
    lending.port.add(&person, "waiting").await.expect("add");
    lending.joined(&bystander, "other").await;

    // Act
    let progress = lending
        .port
        .erase_batch(person.account_id, 10)
        .await
        .expect("erase");

    // Assert
    assert_eq!(progress.remaining, 0);
    let all = lending.port.all(&admin()).await.expect("all");
    let states: Vec<_> = all
        .iter()
        .map(|view| (view.account_id, view.state))
        .collect();
    assert_eq!(states.len(), 2);
    assert!(states.contains(&(person.account_id, StorageMachineState::Removed)));
    assert!(states.contains(&(bystander.account_id, StorageMachineState::Joined)));
    assert!(all.iter().any(|view| view.id == machine.id));
    drop(lending);
    env.finish().await;
}
