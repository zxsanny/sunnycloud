//! The progress announcements' core logic (AZ-4725 AC-1, AC-2): what a run's announcement carries, the time left at
//! the copy's pace, and the pace of the announcements themselves.

use std::time::Duration;

use contracts::{DriveImportChoices, DriveRun, DriveRunFailure, DriveRunState, DriveSkippedFile};
use sc_clock::{Clock, ManualClock, Timestamp};
use uuid::Uuid;

use super::*;

const ACCOUNT: Uuid = Uuid::from_u128(0xA1);

fn run(state: DriveRunState) -> DriveRun {
    DriveRun {
        id: Uuid::from_u128(0xD1),
        state,
        failure: None,
        choices: DriveImportChoices {
            folders: Vec::new(),
            include_shared: false,
            target: "Google Drive".to_owned(),
            keep_in_sync: true,
        },
        files_total: 10,
        bytes_total: 10_000,
        free_bytes: Some(1 << 30),
        files_done: 4,
        bytes_done: 4_000,
        already_there: 1,
        skipped: 2,
        started_at: Timestamp::from_unix_micros(0),
        finished_at: None,
    }
}

fn skipped(path: &str, reason: &str) -> DriveSkippedFile {
    DriveSkippedFile {
        path: path.to_owned(),
        reason: reason.to_owned(),
    }
}

#[test]
fn an_announcement_carries_the_counts_the_time_left_and_the_skipped_files_for_the_owner() {
    // Arrange
    let copying = Copying {
        bytes_then: 1_000,
        elapsed: Duration::from_secs(30),
    };
    let first = vec![
        skipped("Forms/Survey", "a Google Form"),
        skipped("a:b.pdf", "a name sunnycloud does not accept: `:`"),
    ];

    // Act
    let progress = progress_of(
        ACCOUNT,
        &run(DriveRunState::Running),
        first.clone(),
        Some(copying),
    );

    // Assert
    assert_eq!(
        progress,
        DriveImportProgress {
            account: ACCOUNT,
            run: Uuid::from_u128(0xD1),
            state: DriveRunState::Running,
            failure: None,
            files_total: 10,
            files_done: 4,
            bytes_total: 10_000,
            bytes_done: 4_000,
            // 3,000 bytes in 30 s: the 6,000 left take 60 s.
            time_left: Some(Duration::from_secs(60)),
            skipped: 2,
            first_skipped: first,
        }
    );
}

#[test]
fn there_is_no_time_left_before_a_byte_is_copied_or_outside_the_copy() {
    // Arrange
    let none_yet = Copying {
        bytes_then: 4_000,
        elapsed: Duration::from_secs(5),
    };
    let paced = Copying {
        bytes_then: 0,
        elapsed: Duration::from_secs(5),
    };
    let mut failed = run(DriveRunState::Failed);
    failed.failure = Some(DriveRunFailure::ReconnectNeeded);

    // Act
    let before_a_byte = progress_of(
        ACCOUNT,
        &run(DriveRunState::Running),
        Vec::new(),
        Some(none_yet),
    );
    let paused = progress_of(
        ACCOUNT,
        &run(DriveRunState::Paused),
        Vec::new(),
        Some(paced),
    );
    let ended = progress_of(ACCOUNT, &failed, Vec::new(), None);

    // Assert
    assert_eq!(
        (before_a_byte.time_left, paused.time_left, ended.time_left),
        (None, None, None)
    );
    assert_eq!(ended.failure, Some(DriveRunFailure::ReconnectNeeded));
}

#[test]
fn progress_is_announced_at_most_once_an_interval() {
    // Arrange
    let clock = ManualClock::new(Timestamp::from_unix_micros(0));
    let mut pace = Pace::new(Duration::from_secs(1));
    let mut due = Vec::new();

    // Act
    // At 0, 400, 800, 999, 1,000, 1,999 and 2,000 ms.
    for step in [0, 400, 400, 199, 1, 999, 1] {
        clock.tick(Duration::from_millis(step));
        due.push(pace.due(clock.monotonic()));
    }

    // Assert: at 0, then exactly a second later each time, never twice within the second.
    assert_eq!(due, [true, false, false, false, true, false, true]);
}
