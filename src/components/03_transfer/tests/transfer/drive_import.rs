//! The Google Drive import (AZ-4723) on a real PostgreSQL with a fake Google: the job plans and copies a run to the
//! end, a second run copies only what changed, the person's pause, resume and cancel, a file whose commit landed
//! before a restart, the space check, a disconnect, the folder picker, a malformed folder id, and the account erase
//! of the import's rows.

use contracts::{
    DriveImportError, DriveImportService, DriveRunAction, DriveRunFailure, DriveRunState,
};
use std::sync::atomic::Ordering;

use crate::drive_support::{DriveWorld, doc, file, folder, form, pdf};

const TARGET: &str = "Google Drive";

async fn world() -> DriveWorld {
    DriveWorld::new(
        vec![
            folder("f1", "Work", ""),
            file("b1", "report.pdf", "f1", 4000, "md5-1"),
            doc("d1", "Notes", "", 2048),
            form("q1", "Survey", ""),
        ],
        &[
            ("b1", pdf("one", 4000)),
            ("d1", b"PK\x03\x04 notes".to_vec()),
        ],
    )
    .await
}

#[tokio::test]
async fn a_run_is_planned_and_copied_to_the_end_with_exports_and_skips() {
    // Arrange
    let world = world().await;
    let started = world.start(TARGET).await;

    // Act
    let run = world.settle(5).await;

    // Assert
    assert_eq!(started.state, DriveRunState::Planning);
    assert_eq!(
        (run.state, run.files_total, run.files_done, run.skipped),
        (DriveRunState::Done, 2, 2, 1)
    );
    assert_eq!(run.bytes_done, 4000 + 10);
    assert!(run.finished_at.is_some());
    assert_eq!(
        (
            world.live_files("report.pdf").await,
            world.live_files("Notes.docx").await
        ),
        (1, 1)
    );
    assert_eq!(
        (
            world.google.downloads.load(Ordering::SeqCst),
            world.google.exports.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
    assert_eq!(world.rows("google_drive_copies").await, 2);
    world.finish().await;
}

#[tokio::test]
async fn a_second_run_copies_only_the_file_google_changed() {
    // Arrange
    let world = world().await;
    world.start(TARGET).await;
    world.settle(5).await;
    {
        let mut items = world.google.items.lock().expect("items");
        items[1].md5 = Some("md5-2".to_owned());
        let mut contents = world.google.contents.lock().expect("contents");
        contents.insert("b1".to_owned(), pdf("two", 4000));
    }

    // Act
    world.start(TARGET).await;
    let run = world.settle(5).await;

    // Assert
    assert_eq!(
        (
            run.state,
            run.files_total,
            run.already_there,
            run.files_done
        ),
        (DriveRunState::Done, 1, 1, 1)
    );
    assert_eq!(
        (
            world.google.downloads.load(Ordering::SeqCst),
            world.google.exports.load(Ordering::SeqCst)
        ),
        (2, 1)
    );
    assert_eq!(world.revisions("report.pdf").await, 2);
    world.finish().await;
}

#[tokio::test]
async fn pause_resume_and_cancel_move_the_run_and_any_other_pair_is_a_conflict() {
    // Arrange
    let world = world().await;
    let none = world
        .service
        .act(&world.person, DriveRunAction::Pause)
        .await;
    world.start(TARGET).await;

    // Act
    let second = world
        .service
        .start(&world.person, DriveWorld::whole(TARGET))
        .await;
    let paused = world
        .service
        .act(&world.person, DriveRunAction::Pause)
        .await;
    let paused_again = world
        .service
        .act(&world.person, DriveRunAction::Pause)
        .await;
    let resumed = world
        .service
        .act(&world.person, DriveRunAction::Resume)
        .await;
    let cancelled = world
        .service
        .act(&world.person, DriveRunAction::Cancel)
        .await;
    let resumed_after = world
        .service
        .act(&world.person, DriveRunAction::Resume)
        .await;
    let restarted = world
        .service
        .start(&world.person, DriveWorld::whole(TARGET))
        .await;

    // Assert
    assert!(matches!(none, Err(DriveImportError::NoRun)));
    assert!(matches!(second, Err(DriveImportError::StateConflict)));
    assert_eq!(paused.expect("paused").state, DriveRunState::Paused);
    assert!(matches!(paused_again, Err(DriveImportError::StateConflict)));
    assert_eq!(resumed.expect("resumed").state, DriveRunState::Planning);
    let cancelled = cancelled.expect("cancelled");
    assert_eq!(cancelled.state, DriveRunState::Cancelled);
    assert!(cancelled.finished_at.is_some());
    assert!(matches!(
        resumed_after,
        Err(DriveImportError::StateConflict)
    ));
    assert_eq!(restarted.expect("a new run").state, DriveRunState::Planning);
    world.finish().await;
}

#[tokio::test]
async fn a_paused_run_is_left_alone_until_it_is_resumed() {
    // Arrange
    let world = world().await;
    world.start(TARGET).await;
    world
        .service
        .act(&world.person, DriveRunAction::Pause)
        .await
        .expect("paused");

    // Act
    let while_paused = world.cycle().await;
    let state_while_paused = world.current().await.state;
    world
        .service
        .act(&world.person, DriveRunAction::Resume)
        .await
        .expect("resumed");
    let run = world.settle(5).await;

    // Assert
    assert_eq!(
        (while_paused, state_while_paused),
        (0, DriveRunState::Paused)
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), 1);
    assert_eq!((run.state, run.files_done), (DriveRunState::Done, 2));
    world.finish().await;
}

#[tokio::test]
async fn a_file_whose_commit_landed_before_a_restart_is_counted_and_not_copied_again() {
    // Arrange
    let world = world().await;
    world.start(TARGET).await;
    world.settle(5).await;
    let account = world.rig.account;
    world
        .rig
        .exec(&format!(
            "UPDATE google_drive_run_files SET state = 'writing' WHERE account_id = '{account}' \
             AND drive_id = 'b1'"
        ))
        .await;
    world
        .rig
        .exec(&format!(
            "UPDATE google_drive_runs SET state = 'running', finished_at = NULL, files_done = 1, \
             bytes_done = 10, lease_until = NULL WHERE account_id = '{account}'"
        ))
        .await;

    // Act
    let run = world.settle(5).await;

    // Assert
    assert_eq!(
        (run.state, run.files_done, run.bytes_done),
        (DriveRunState::Done, 2, 4010)
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), 1);
    assert_eq!(world.revisions("report.pdf").await, 1);
    world.finish().await;
}

#[tokio::test]
async fn a_drive_larger_than_the_free_space_fails_before_any_copy() {
    // Arrange
    let world = world().await;
    world
        .rig
        .exec(&format!(
            "UPDATE quota SET limit_bytes = 3000 WHERE account_id = '{}'",
            world.rig.account
        ))
        .await;
    world.start(TARGET).await;

    // Act
    let run = world.settle(5).await;

    // Assert
    assert_eq!(run.state, DriveRunState::Failed);
    assert!(
        matches!(run.failure, Some(DriveRunFailure::NoSpace { needed, free }) if needed > free),
        "{:?}",
        run.failure
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), 0);
    world.finish().await;
}

#[tokio::test]
async fn a_disconnect_ends_the_run_disconnected() {
    // Arrange
    let world = world().await;
    world.start(TARGET).await;
    world.access.connected.store(false, Ordering::SeqCst);

    // Act
    let run = world.settle(5).await;

    // Assert
    assert_eq!(
        (run.state, run.failure),
        (DriveRunState::Failed, Some(DriveRunFailure::Disconnected))
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), 0);
    world.finish().await;
}

#[tokio::test]
async fn a_listing_google_refuses_ends_the_run_instead_of_listing_again_every_cycle() {
    // Arrange
    let world = world().await;
    world.google.refuse_listing.store(true, Ordering::SeqCst);
    world.start(TARGET).await;

    // Act
    let run = world.settle(5).await;

    // Assert
    assert_eq!(
        (run.state, run.failure),
        (DriveRunState::Failed, Some(DriveRunFailure::ListingRefused))
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), 0);
    world.finish().await;
}

#[tokio::test]
async fn a_start_with_a_folder_id_drive_could_not_have_made_is_refused_and_no_run_exists() {
    // Arrange
    let world = world().await;
    let choices = contracts::DriveImportChoices {
        folders: vec!["f1".into(), "x' or '1'='1".into()],
        ..DriveWorld::whole(TARGET)
    };

    // Act
    let started = world.service.start(&world.person, choices).await;

    // Assert
    assert!(matches!(started, Err(DriveImportError::FolderInvalid)));
    assert_eq!(world.rows("google_drive_runs").await, 0);
    world.finish().await;
}

#[tokio::test]
async fn the_picker_lists_a_folder_s_subfolders_and_refuses_a_malformed_parent_without_asking_google()
 {
    // Arrange
    let world = world().await;

    // Act
    let top = world.service.folders(&world.person, None).await;
    let inside = world.service.folders(&world.person, Some("f1")).await;
    let reads_before = world.google.folder_reads.load(Ordering::SeqCst);
    let malformed = world
        .service
        .folders(&world.person, Some("f1' or '1'='1"))
        .await;

    // Assert
    let names: Vec<String> = top
        .expect("the top")
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, vec!["Work".to_owned()]);
    assert!(inside.expect("inside Work").is_empty());
    assert!(matches!(malformed, Err(DriveImportError::FolderInvalid)));
    assert_eq!(
        world.google.folder_reads.load(Ordering::SeqCst),
        reads_before
    );
    world.finish().await;
}

#[tokio::test]
async fn the_account_erase_removes_the_import_rows_a_few_at_a_time() {
    // Arrange
    let world = world().await;
    world.start(TARGET).await;
    world.settle(5).await;
    let lifecycle = world.rig.lifecycle();
    let account = world.rig.account;

    // Act
    let first = contracts::AccountLifecycleHook::erase_batch(&lifecycle, account, 2)
        .await
        .expect("an erase batch");
    let mut remaining = first.remaining;
    for _ in 0..20 {
        if remaining == 0 {
            break;
        }
        remaining = contracts::AccountLifecycleHook::erase_batch(&lifecycle, account, 2)
            .await
            .expect("an erase batch")
            .remaining;
    }

    // Assert
    assert!(first.remaining > 0);
    assert_eq!(remaining, 0);
    let left = world.rows("google_drive_runs").await
        + world.rows("google_drive_run_files").await
        + world.rows("google_drive_copies").await
        + world.rows("google_drive_run_folders").await;
    assert_eq!(left, 0);
    drop(lifecycle);
    world.finish().await;
}
