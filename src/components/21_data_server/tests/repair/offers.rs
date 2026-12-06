//! AC-4: an offer for a file the main server does not consider damaged (also one another data server repaired
//! first), from a data server it does not know, or one that fails verification is refused and the stored file stays
//! as it is.

use contracts::{RepairIntake as _, RepairIntakeError, RepairOutcome};
use uuid::Uuid;

use crate::copy_support::{Env, data};
use crate::link::body;
use crate::support::{
    copy_all, copy_file, damage_main, engine, main_file, marked, on_disk, repair, repaired_rows,
};

#[tokio::test]
async fn an_offer_for_a_sound_file_or_from_an_unknown_data_server_is_not_eligible() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let sound = env.committed(&data(30, 50_000)).await;
    let damaged = env.committed(&data(31, 50_000)).await;
    copy_all(&env, &ds).await;
    damage_main(&env, damaged).await;
    let sound_main = on_disk(&main_file(&env, sound));
    let damaged_main = on_disk(&main_file(&env, damaged));
    let copy = on_disk(&copy_file(&ds, damaged));
    let intake = &env.main.intake;

    // Act
    let unwanted = intake
        .offer(ds.id, sound, sound_main.len() as u64, body(&sound_main))
        .await;
    let unknown = intake
        .offer(Uuid::new_v4(), damaged, copy.len() as u64, body(&copy))
        .await;

    // Assert
    assert!(matches!(unwanted, Err(RepairIntakeError::NotEligible)));
    assert!(matches!(unknown, Err(RepairIntakeError::NotEligible)));
    assert_eq!(on_disk(&main_file(&env, sound)), sound_main);
    assert_eq!(on_disk(&main_file(&env, damaged)), damaged_main);
    assert!(marked(&env, damaged).await);
    drop(ds);
    env.finish().await;
}

#[tokio::test]
async fn an_offer_that_fails_verification_is_rejected_and_changes_nothing() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(32, 70_000)).await;
    copy_all(&env, &ds).await;
    damage_main(&env, blob_id).await;
    let damaged_main = on_disk(&main_file(&env, blob_id));
    let mut wrong = on_disk(&copy_file(&ds, blob_id));
    let middle = wrong.len() / 3;
    wrong[middle] ^= 0x10;

    // Act
    let outcome = env
        .main
        .intake
        .offer(ds.id, blob_id, wrong.len() as u64, body(&wrong))
        .await
        .expect("offer");

    // Assert
    assert_eq!(outcome, RepairOutcome::Rejected);
    assert_eq!(on_disk(&main_file(&env, blob_id)), damaged_main);
    assert!(marked(&env, blob_id).await);
    assert!(repaired_rows(&env).await.is_empty());
    drop(ds);
    env.finish().await;
}

#[tokio::test]
async fn of_two_data_servers_offering_the_same_file_only_the_first_repairs_it() {
    // Arrange
    let env = Env::new().await;
    let first = env.data_server("first").await;
    let second = env.data_server("second").await;
    let blob_id = env.committed(&data(33, 90_000)).await;
    copy_all(&env, &first).await;
    copy_all(&env, &second).await;
    damage_main(&env, blob_id).await;
    let (first_engine, second_engine) = (engine(&env, &first), engine(&env, &second));
    let copy = on_disk(&copy_file(&second, blob_id));

    // Act
    let (one, two) = tokio::join!(repair(&first_engine), repair(&second_engine));
    let late = env
        .main
        .intake
        .offer(second.id, blob_id, copy.len() as u64, body(&copy))
        .await;

    // Assert
    assert_eq!(one.repaired + two.repaired, 1, "{one:?} {two:?}");
    assert!(
        matches!(late, Err(RepairIntakeError::NotEligible)),
        "already repaired"
    );
    assert_eq!(repaired_rows(&env).await.len(), 1);
    assert!(!marked(&env, blob_id).await);
    drop((first_engine, second_engine, first, second));
    env.finish().await;
}
