//! AZ-4516 AC-3: an offer travels in pieces. An offer cut in the middle resumes from the bytes the main server holds,
//! a piece at any other offset is answered with the staged length, and the file is checked again at the end.

use contracts::{PieceOutcome, RepairIntake as _, RepairIntakeError, RepairOutcome};

use crate::repair::copy_support::{Env, data};
use crate::repair::link::{body, offer_all};
use crate::repair::support::{
    copy_all, copy_file, damage_main, engine, main_file, main_staged, main_whole, marked, on_disk,
    repair,
};

#[tokio::test]
async fn an_offer_cut_in_the_middle_resumes_from_the_bytes_the_main_server_holds() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(90, 110_000)).await;
    copy_all(&env, &ds).await;
    let stored = on_disk(&main_file(&env, blob_id));
    damage_main(&env, blob_id).await;
    ds.link.state().cut_piece_after = Some(7_000);
    let first_engine = engine(&env, &ds);

    // Act
    let cut = first_engine.repair_step(100).await;
    let held_after_cut = main_staged(&env, ds.id, blob_id);
    let restarted = engine(&env, &ds);
    ds.link.state().pieces.clear();
    let resumed = repair(&restarted).await;

    // Assert
    assert!(cut.is_err(), "the step ends, the next pass resumes");
    assert_eq!(held_after_cut, 7_000, "the bytes that arrived are kept");
    assert_eq!(resumed.repaired, 1);
    let sent = ds.link.state().pieces.clone();
    let first_with_bytes = sent.iter().find(|(_, _, len)| *len > 0).expect("a piece");
    assert_eq!(
        first_with_bytes.1, 7_000,
        "the sender resumes, not restarts"
    );
    let resent: usize = sent.iter().map(|(_, _, len)| *len).sum();
    assert_eq!(resent, stored.len() - 7_000);
    assert!(main_whole(&env, blob_id, &stored).await);
    assert!(!marked(&env, blob_id).await);
    assert_eq!(main_staged(&env, ds.id, blob_id), 0, "nothing left staged");
    drop((first_engine, restarted, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_piece_at_the_wrong_offset_is_answered_with_the_staged_length_and_stages_nothing() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(91, 90_000)).await;
    copy_all(&env, &ds).await;
    damage_main(&env, blob_id).await;
    let copy = on_disk(&copy_file(&ds, blob_id));
    let (intake, len) = (&env.main.intake, copy.len() as u64);

    // Act
    let first = intake
        .offer_piece(ds.id, blob_id, len, 0, body(&copy[..30_000]))
        .await
        .expect("first piece");
    let ahead = intake
        .offer_piece(ds.id, blob_id, len, 50_000, body(&copy[50_000..60_000]))
        .await
        .expect("piece ahead");
    let behind = intake
        .offer_piece(ds.id, blob_id, len, 10_000, body(&copy[10_000..20_000]))
        .await
        .expect("piece behind");
    let held = main_staged(&env, ds.id, blob_id);
    let last = intake
        .offer_piece(ds.id, blob_id, len, 30_000, body(&copy[30_000..]))
        .await
        .expect("last piece");

    // Assert
    assert_eq!(first, PieceOutcome::Staged { received: 30_000 });
    assert_eq!(ahead, PieceOutcome::Staged { received: 30_000 });
    assert_eq!(behind, PieceOutcome::Staged { received: 30_000 });
    assert_eq!(held, 30_000);
    assert_eq!(last, PieceOutcome::Finished(RepairOutcome::Repaired));
    drop(ds);
    env.finish().await;
}

#[tokio::test]
async fn an_offer_started_before_another_data_server_repaired_the_file_is_refused_when_it_ends() {
    // Arrange
    let env = Env::new().await;
    let slow = env.data_server("slow").await;
    let quick = env.data_server("quick").await;
    let blob_id = env.committed(&data(92, 80_000)).await;
    copy_all(&env, &slow).await;
    copy_all(&env, &quick).await;
    damage_main(&env, blob_id).await;
    let slow_copy = on_disk(&copy_file(&slow, blob_id));
    let quick_copy = on_disk(&copy_file(&quick, blob_id));
    let intake = &env.main.intake;
    let started = intake
        .offer_piece(
            slow.id,
            blob_id,
            slow_copy.len() as u64,
            0,
            body(&slow_copy[..20_000]),
        )
        .await
        .expect("first piece");

    // Act
    let other = offer_all(intake, quick.id, blob_id, &quick_copy, 25_000).await;
    let end = intake
        .offer_piece(
            slow.id,
            blob_id,
            slow_copy.len() as u64,
            20_000,
            body(&slow_copy[20_000..]),
        )
        .await;

    // Assert
    assert_eq!(started, PieceOutcome::Staged { received: 20_000 });
    assert_eq!(other.expect("other offer"), RepairOutcome::Repaired);
    assert!(matches!(end, Err(RepairIntakeError::NotEligible)));
    assert_eq!(main_staged(&env, slow.id, blob_id), 0, "dropped");
    drop((slow, quick));
    env.finish().await;
}
