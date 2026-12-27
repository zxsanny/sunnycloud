//! AC-1: one run at a time, and no lease after a process dies.

use std::time::Duration;

use mobile_backup::{BackupOutcome, SkipReason, Trigger};

use crate::run_backup::support::{Rig, ctx};

fn rig_with_100_assets() -> Rig {
    let rig = Rig::new(8, 50);
    for id in 1..=100 {
        rig.source.add(id, 1024);
    }
    rig
}

#[tokio::test]
async fn a_second_run_while_one_runs_is_skipped_with_no_sync_call_and_later_runs_proceed() {
    // Arrange
    let rig = rig_with_100_assets();
    let gate = rig.api.close_gate();
    let first = tokio::spawn({
        let (backup, source) = (rig.backup.clone(), rig.source.clone());
        async move { backup.run_backup(ctx(Trigger::MediaChange), source).await }
    });
    gate.entered.notified().await;
    let calls_before = rig.api.record().calls;

    // Act
    let second = rig.try_run(Trigger::AppOpen).await.expect("second run");
    let calls_after = rig.api.record().calls;
    rig.api.open_gate(&gate);
    let first = first.await.expect("first task").expect("first run");
    let third = rig.run(Trigger::CatchUp).await;

    // Assert
    assert_eq!(second, BackupOutcome::Skipped(SkipReason::AlreadyRunning));
    assert_eq!(
        calls_after, calls_before,
        "the skipped run made a sync call"
    );
    assert_eq!(first, BackupOutcome::Completed);
    assert_eq!(third, BackupOutcome::Completed);
    assert_eq!(rig.server.file_count(), 100);
}

#[tokio::test]
async fn a_run_after_a_process_restart_during_a_run_starts_without_waiting_for_a_lease() {
    // Arrange
    let mut rig = rig_with_100_assets();
    let gate = rig.api.close_gate();
    let dying = tokio::spawn({
        let (backup, source) = (rig.backup.clone(), rig.source.clone());
        async move { backup.run_backup(ctx(Trigger::MediaChange), source).await }
    });
    gate.entered.notified().await;
    dying.abort();
    assert!(dying.await.expect_err("the run was cut").is_cancelled());

    // Act
    rig.restart();
    let outcome = tokio::time::timeout(Duration::from_secs(30), rig.run(Trigger::AppOpen))
        .await
        .expect("the run did not wait");

    // Assert
    assert_eq!(outcome, BackupOutcome::Completed);
    assert_eq!(rig.server.file_count(), 100);
    assert_eq!(rig.db.count("uploaded"), 100);
}

#[tokio::test]
async fn the_open_app_and_the_background_starting_at_once_leave_one_file_per_new_photo_in_twenty_rounds()
 {
    // Arrange
    let rig = Rig::new(8, 50);
    let mut outcomes = Vec::new();

    // Act: each round one new photo, and the app-open run and the photo trigger's run start together
    for round in 1..=20 {
        rig.source.add(round, 1024);
        let (open, background) =
            tokio::join!(rig.run(Trigger::AppOpen), rig.run(Trigger::MediaChange));
        outcomes.push((round, open, background, rig.server.file_count()));
    }

    // Assert: one of the two runs does the work; the other is skipped or finds nothing left to send
    let skipped = BackupOutcome::Skipped(SkipReason::AlreadyRunning);
    for (round, open, background, files) in outcomes {
        assert_eq!(files, round as usize, "round {round}: one file per photo");
        assert!(
            [&open, &background].contains(&&BackupOutcome::Completed),
            "round {round}: {open:?} {background:?}"
        );
        assert!(
            [open, background]
                .iter()
                .all(|it| *it == BackupOutcome::Completed || *it == skipped),
            "round {round}"
        );
    }
    assert_eq!(
        rig.db.keys().len(),
        20,
        "the checkpoint holds one upload per photo"
    );
}
