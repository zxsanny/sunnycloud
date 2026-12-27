//! The progress announcements of a Google Drive import (AZ-4725) on a real PostgreSQL with a fake Google: the
//! person's start and actions and each state change of the job are announced at once, with the counts, the free
//! space and the skipped files and their reasons; while a run copies, at most one announcement a second, with the time left.

use std::sync::Arc;
use std::time::Duration;

use contracts::{DriveImportService, DriveRunAction, DriveRunState, DriveSkippedFile};

use crate::transfer::drive_support::{DriveWorld, PROGRESS, file, form, pdf};

const TARGET: &str = "Google Drive";

#[tokio::test]
async fn a_start_and_each_state_change_are_announced_with_the_counts_and_the_skipped_files() {
    // Arrange
    let world = DriveWorld::new(
        vec![
            file("b1", "a.pdf", "", 1000, "md5-a"),
            file("b2", "b.pdf", "", 2000, "md5-b"),
            form("q1", "Survey", ""),
        ],
        &[("b1", pdf("a", 1000)), ("b2", pdf("b", 2000))],
    )
    .await;

    // Act
    world.start(TARGET).await;
    let run = world.settle(5).await;

    // Assert
    let heard = world.progress.take();
    let states: Vec<DriveRunState> = heard.iter().map(|progress| progress.state).collect();
    assert_eq!(
        states,
        [
            DriveRunState::Planning,
            DriveRunState::Running,
            DriveRunState::Done
        ]
    );
    let done = heard.last().expect("the done announcement");
    assert_eq!(done.account, world.rig.account);
    assert_eq!(
        (
            done.files_total,
            done.files_done,
            done.bytes_total,
            done.bytes_done,
            done.skipped,
            done.time_left
        ),
        (2, 2, 3000, 3000, 1, None)
    );
    assert_eq!(
        done.first_skipped,
        [DriveSkippedFile {
            path: "Survey".to_owned(),
            reason: "a Google Form cannot be exported".to_owned(),
        }]
    );
    // The page's first read (REST) names the same skipped files and the free space the frames carry (D18).
    assert_eq!(run.first_skipped, done.first_skipped);
    assert!(done.free_bytes.is_some());
    assert_eq!(heard[1].free_bytes, run.free_bytes);
    world.finish().await;
}

#[tokio::test]
async fn the_persons_pause_resume_and_cancel_are_announced_at_once() {
    // Arrange
    let world = DriveWorld::new(
        vec![file("b1", "a.pdf", "", 1000, "md5-a")],
        &[("b1", pdf("a", 1000))],
    )
    .await;
    world.start(TARGET).await;

    // Act
    for action in [
        DriveRunAction::Pause,
        DriveRunAction::Resume,
        DriveRunAction::Cancel,
    ] {
        world
            .service
            .act(&world.person, action)
            .await
            .expect("the action");
    }

    // Assert
    let states: Vec<DriveRunState> = world
        .progress
        .take()
        .iter()
        .map(|progress| progress.state)
        .collect();
    assert_eq!(
        states,
        [
            DriveRunState::Planning,
            DriveRunState::Paused,
            DriveRunState::Planning,
            DriveRunState::Cancelled
        ]
    );
    world.finish().await;
}

#[tokio::test]
async fn while_a_run_copies_progress_is_announced_at_most_once_a_second_with_the_time_left() {
    // Arrange: five files of 1,000 bytes, each taking 400 ms to download.
    let names = ["a", "b", "c", "d", "e"];
    let items = names
        .iter()
        .map(|name| {
            file(
                name,
                &format!("{name}.pdf"),
                "",
                1000,
                &format!("md5-{name}"),
            )
        })
        .collect();
    let contents: Vec<(&str, Vec<u8>)> =
        names.iter().map(|name| (*name, pdf(name, 1000))).collect();
    let world = DriveWorld::new(items, &contents).await;
    *world.google.download_times.lock().expect("download times") = Some((
        Arc::clone(&world.rig.clock),
        vec![Duration::from_millis(400); 5],
    ));
    world.start(TARGET).await;
    let gate = world.hold_downloads();

    // Act
    tokio::join!(world.settle(5), world.release_in_turn(&gate, 5, &[3]));

    // Assert: one announcement within the copy, at 1.2 s (the third file); never two within `PROGRESS`.
    let heard = world.progress.take();
    let copying: Vec<_> = heard
        .iter()
        .filter(|progress| progress.state == DriveRunState::Running && progress.files_done > 0)
        .collect();
    assert_eq!(PROGRESS, Duration::from_secs(1));
    assert_eq!(copying.len(), 1);
    // 3,000 bytes in 1.2 s: the 2,000 left take 0.8 s.
    assert_eq!(
        (
            copying[0].files_done,
            copying[0].bytes_done,
            copying[0].time_left
        ),
        (3, 3000, Some(Duration::from_millis(800)))
    );
    assert_eq!(
        heard.last().map(|progress| progress.state),
        Some(DriveRunState::Done)
    );
    world.finish().await;
}

#[tokio::test]
async fn the_last_files_of_a_copy_that_stops_at_the_cycles_end_are_announced_at_once() {
    // Arrange: the first file takes nearly the whole cycle (`BUDGET`, 300 s), the next two a moment, inside one
    // `PROGRESS` interval, and the cycle ends after them.
    let names = ["a", "b", "c"];
    let items = names
        .iter()
        .map(|name| {
            file(
                name,
                &format!("{name}.pdf"),
                "",
                1000,
                &format!("md5-{name}"),
            )
        })
        .collect();
    let contents: Vec<(&str, Vec<u8>)> =
        names.iter().map(|name| (*name, pdf(name, 1000))).collect();
    let world = DriveWorld::new(items, &contents).await;
    let times = [299_800, 100, 200].map(Duration::from_millis).to_vec();
    *world.google.download_times.lock().expect("download times") =
        Some((Arc::clone(&world.rig.clock), times));
    world.start(TARGET).await;
    let gate = world.hold_downloads();

    // Act
    tokio::join!(world.settle(5), world.release_in_turn(&gate, 3, &[1]));

    // Assert: the pace announced the first file; the end of the cycle announced all three before the run was done.
    let running: Vec<u64> = world
        .progress
        .take()
        .iter()
        .filter(|progress| progress.state == DriveRunState::Running)
        .map(|progress| progress.files_done)
        .collect();
    assert_eq!(running, [0, 1, 3]);
    world.finish().await;
}
