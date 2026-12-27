//! "Keep in sync" of a Google Drive import (AZ-4724) on a real PostgreSQL with a fake Google: after the copy the run
//! follows the change list once its interval has passed; new and changed files are copied, trashed ones kept, moves
//! and renames followed, a new folder plans the run again; a token Google refuses plans it again and copies only
//! what changed; Google busy waits the interval; a folder the person deleted here is not filled again; a second new
//! file of the same name is skipped; "Keep in sync" off stops the reads and on resumes from the kept token.

use std::sync::atomic::Ordering;

use contracts::{DriveImportError, DriveImportService, DriveRunAction, DriveRunState};
use uuid::Uuid;

use crate::transfer::drive_support::{DriveWorld, SYNC, doc, file, folder, pdf};

const TARGET: &str = "Google Drive";

/// "Work" with `report.pdf`, and the doc "Notes", copied; the run is syncing.
async fn synced_world() -> DriveWorld {
    let world = DriveWorld::new(
        vec![
            folder("f1", "Work", ""),
            file("b1", "report.pdf", "f1", 4000, "md5-1"),
            doc("d1", "Notes", "", 2048),
        ],
        &[
            ("b1", pdf("one", 4000)),
            ("d1", b"PK\x03\x04 notes".to_vec()),
        ],
    )
    .await;
    let choices = contracts::DriveImportChoices {
        keep_in_sync: true,
        ..DriveWorld::whole(TARGET)
    };
    world.start_with(choices).await;
    let run = world.settle(5).await;
    assert_eq!(
        (run.state, run.files_done),
        (DriveRunState::Syncing, 2),
        "the copy ends syncing"
    );
    world
}

/// The account's live nodes of `kind` named `name`, in a folder named `parent`.
async fn live_in(world: &DriveWorld, kind: &str, name: &str, parent: &str) -> i64 {
    world
        .rig
        .count(&format!(
            "SELECT count(*) FROM nodes c JOIN nodes p ON p.id = c.parent_id \
             WHERE c.account_id = '{}' AND c.kind = '{kind}' AND c.name = '{name}' AND p.name = '{parent}' \
             AND c.deleted_at IS NULL",
            world.rig.account
        ))
        .await
}

#[tokio::test]
async fn a_sync_copies_new_and_changed_files_and_keeps_the_trashed_ones() {
    // Arrange
    let world = synced_world().await;
    world.google.edit(
        file("b2", "plan.pdf", "f1", 3000, "md5-2"),
        Some(pdf("two", 3000)),
    );
    world.google.edit(
        file("b1", "report.pdf", "f1", 4100, "md5-1b"),
        Some(pdf("one-b", 4100)),
    );
    world.google.trash("d1");

    // Act
    let run = world.next_sync(5).await;

    // Assert
    assert_eq!(
        (run.state, run.files_total, run.files_done),
        (DriveRunState::Syncing, 4, 4)
    );
    assert_eq!(live_in(&world, "file", "plan.pdf", "Work").await, 1);
    assert_eq!(world.revisions("report.pdf").await, 2);
    assert_eq!(world.live_files("Notes.docx").await, 1, "kept here");
    world.finish().await;
}

#[tokio::test]
async fn a_file_and_a_folder_moved_or_renamed_in_drive_are_moved_here_without_a_copy() {
    // Arrange
    let world = synced_world().await;
    let downloads = world.google.downloads.load(Ordering::SeqCst);
    world.google.edit(folder("f1", "Jobs", ""), None);
    world
        .google
        .edit(file("b1", "old-report.pdf", "", 4000, "md5-1"), None);

    // Act
    let run = world.next_sync(5).await;

    // Assert
    assert_eq!(run.state, DriveRunState::Syncing);
    assert_eq!(live_in(&world, "folder", "Jobs", TARGET).await, 1);
    assert_eq!(live_in(&world, "folder", "Work", TARGET).await, 0);
    assert_eq!(live_in(&world, "file", "old-report.pdf", TARGET).await, 1);
    assert_eq!(world.revisions("old-report.pdf").await, 1);
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), downloads);
    world.finish().await;
}

#[tokio::test]
async fn a_new_folder_is_created_and_the_run_planned_again_copying_only_what_is_new() {
    // Arrange: a new folder in "Work", a new file in it, and report.pdf moved into it.
    let world = synced_world().await;
    let downloads = world.google.downloads.load(Ordering::SeqCst);
    let exports = world.google.exports.load(Ordering::SeqCst);
    world.google.edit(folder("f2", "Archive", "f1"), None);
    world.google.edit(
        file("b3", "scan.pdf", "f2", 1000, "md5-3"),
        Some(pdf("three", 1000)),
    );
    world
        .google
        .edit(file("b1", "report.pdf", "f2", 4000, "md5-1"), None);

    // Act
    let run = world.next_sync(8).await;

    // Assert
    assert_eq!(run.state, DriveRunState::Syncing);
    assert_eq!(live_in(&world, "file", "scan.pdf", "Archive").await, 1);
    assert_eq!(live_in(&world, "file", "report.pdf", "Archive").await, 1);
    assert_eq!(
        world.live_files("report.pdf").await,
        1,
        "moved, not copied again"
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), downloads + 1);
    assert_eq!(world.google.exports.load(Ordering::SeqCst), exports);
    world.finish().await;
}

#[tokio::test]
async fn a_change_token_google_refuses_plans_the_run_again_and_copies_only_what_changed() {
    // Arrange
    let world = synced_world().await;
    let downloads = world.google.downloads.load(Ordering::SeqCst);
    let exports = world.google.exports.load(Ordering::SeqCst);
    let reads = world.google.change_reads.load(Ordering::SeqCst);
    world.google.refuse_changes.store(true, Ordering::SeqCst);
    world.google.edit(
        file("b1", "report.pdf", "f1", 4100, "md5-1b"),
        Some(pdf("one-b", 4100)),
    );

    // Act
    let run = world.next_sync(5).await;

    // Assert
    assert_eq!(
        world.google.change_reads.load(Ordering::SeqCst),
        reads + 1,
        "one refused read, then a plan with no change list"
    );
    assert_eq!(
        (
            run.state,
            run.files_total,
            run.files_done,
            run.already_there
        ),
        (DriveRunState::Syncing, 1, 1, 1)
    );
    assert_eq!(world.google.downloads.load(Ordering::SeqCst), downloads + 1);
    assert_eq!(world.google.exports.load(Ordering::SeqCst), exports);
    assert_eq!(world.revisions("report.pdf").await, 2);
    world.finish().await;
}

#[tokio::test]
async fn keep_in_sync_off_stops_the_reads_and_on_resumes_from_the_kept_token() {
    // Arrange
    let world = synced_world().await;
    let reads = world.google.change_reads.load(Ordering::SeqCst);

    // Act
    let off = world
        .service
        .act(&world.person, DriveRunAction::SyncOff)
        .await
        .expect("sync off");
    world.google.edit(
        file("b2", "plan.pdf", "f1", 3000, "md5-2"),
        Some(pdf("two", 3000)),
    );
    let while_off = world.next_sync(3).await;
    let reads_while_off = world.google.change_reads.load(Ordering::SeqCst);
    let on = world
        .service
        .act(&world.person, DriveRunAction::SyncOn)
        .await
        .expect("sync on");
    let run = world.settle(5).await;

    // Assert
    assert_eq!(
        (
            off.state,
            off.choices.keep_in_sync,
            off.finished_at.is_some()
        ),
        (DriveRunState::Done, false, true)
    );
    assert_eq!(while_off.state, DriveRunState::Done);
    assert_eq!(reads_while_off, reads);
    assert_eq!(
        (on.state, on.choices.keep_in_sync, on.finished_at),
        (DriveRunState::Syncing, true, None)
    );
    assert_eq!(run.state, DriveRunState::Syncing);
    assert_eq!(live_in(&world, "file", "plan.pdf", "Work").await, 1);
    world.finish().await;
}

#[tokio::test]
async fn a_syncing_run_reads_the_change_list_once_its_interval_has_passed_and_blocks_a_second_start()
 {
    // Arrange
    let world = synced_world().await;
    let reads = world.google.change_reads.load(Ordering::SeqCst);

    // Act
    world.cycle().await;
    let early = world.google.change_reads.load(Ordering::SeqCst);
    world.rig.clock.tick(SYNC);
    world.cycle().await;
    let due = world.google.change_reads.load(Ordering::SeqCst);
    let second = world
        .service
        .start(&world.person, DriveWorld::whole(TARGET))
        .await;
    let cancelled = world
        .service
        .act(&world.person, DriveRunAction::Cancel)
        .await
        .expect("cancel");

    // Assert
    assert_eq!(early, reads);
    assert_eq!(due, reads + 1);
    assert!(matches!(second, Err(DriveImportError::StateConflict)));
    assert_eq!(cancelled.state, DriveRunState::Cancelled);
    world.finish().await;
}

#[tokio::test]
async fn google_busy_during_a_sync_waits_the_interval_rather_than_the_next_cycle() {
    // Arrange
    let world = synced_world().await;
    let reads = world.google.change_reads.load(Ordering::SeqCst);
    world.google.busy_changes.store(true, Ordering::SeqCst);
    world.rig.clock.tick(SYNC);

    // Act
    world.cycle().await;
    world.cycle().await;
    let while_busy = world.google.change_reads.load(Ordering::SeqCst);
    world.google.busy_changes.store(false, Ordering::SeqCst);
    world.rig.clock.tick(SYNC);
    world.cycle().await;

    // Assert
    assert_eq!(while_busy, reads + 1);
    assert_eq!(world.google.change_reads.load(Ordering::SeqCst), reads + 2);
    assert_eq!(world.current().await.state, DriveRunState::Syncing);
    world.finish().await;
}

#[tokio::test]
async fn a_new_file_in_a_folder_the_person_deleted_here_is_not_copied_and_the_run_keeps_syncing() {
    // Arrange
    let world = synced_world().await;
    let mut conn = world.rig.owner().await;
    let work: Uuid = sqlx::query_scalar(
        "SELECT id FROM nodes WHERE account_id = $1 AND kind = 'folder' AND name = 'Work' AND deleted_at IS NULL",
    )
    .bind(world.rig.account)
    .fetch_one(&mut conn)
    .await
    .expect("the folder Work");
    world
        .rig
        .commit
        .tree_service()
        .delete_node(world.rig.account, work, None)
        .await
        .expect("Work deleted here");
    world.google.edit(
        file("b2", "plan.pdf", "f1", 3000, "md5-2"),
        Some(pdf("two", 3000)),
    );

    // Act
    let run = world.next_sync(5).await;

    // Assert
    assert_eq!(
        (run.state, run.files_total, run.failure),
        (DriveRunState::Syncing, 2, None)
    );
    assert_eq!(world.live_files("plan.pdf").await, 0);
    crate::transfer::start_support::close(conn).await;
    world.finish().await;
}

#[tokio::test]
async fn two_new_files_of_one_name_in_one_folder_copy_the_first_and_skip_the_second() {
    // Arrange
    let world = synced_world().await;
    let skipped = world.current().await.skipped;
    world.google.edit(
        file("b2", "plan.pdf", "f1", 3000, "md5-2"),
        Some(pdf("two", 3000)),
    );
    world.google.edit(
        file("b3", "plan.pdf", "f1", 3500, "md5-3"),
        Some(pdf("three", 3500)),
    );

    // Act
    let run = world.next_sync(5).await;

    // Assert
    assert_eq!(
        (run.state, run.files_total, run.files_done, run.skipped),
        (DriveRunState::Syncing, 3, 3, skipped + 1)
    );
    assert_eq!(world.revisions("plan.pdf").await, 1);
    world.finish().await;
}
