//! D43: an original that could not be read is not lost. It waits while the cause can pass, and any other failure is
//! tried again when the app is opened, at most three times.

use std::io::ErrorKind;

use mobile_backup::Trigger;
use sync_core::SyncError;

use crate::run_backup::support::Rig;

#[tokio::test]
async fn a_failed_photo_is_tried_again_only_when_the_app_is_opened() {
    // Arrange
    let rig = Rig::new(8, 50);
    rig.source.add(1, 2000);
    rig.source.set_broken(1, true);
    rig.run(Trigger::MediaChange).await;
    rig.source.set_broken(1, false);
    rig.run(Trigger::MediaChange).await;
    rig.run(Trigger::CatchUp).await;
    assert_eq!((rig.db.count("failed"), rig.source.opens_of(1)), (1, 1));

    // Act
    rig.run(Trigger::AppOpen).await;
    let status = rig.core.status().expect("status");

    // Assert
    assert_eq!((status.uploaded, status.skipped.failed), (1, 0));
    assert_eq!(status.last_error, None);
}

#[tokio::test]
async fn a_photo_that_keeps_failing_is_tried_three_more_times_and_again_after_it_changes() {
    // Arrange
    let rig = Rig::new(8, 50);
    rig.source.add(1, 2000);
    rig.source.set_broken(1, true);
    rig.run(Trigger::MediaChange).await;

    // Act
    for _ in 0..5 {
        rig.run(Trigger::AppOpen).await;
    }
    let status = rig.core.status().expect("status");

    // Assert
    assert_eq!(rig.source.opens_of(1), 4);
    assert_eq!((status.skipped.failed, status.pending), (1, 0));

    // Act: new content has its own retries.
    rig.source.edit(1);
    for _ in 0..5 {
        rig.run(Trigger::AppOpen).await;
    }

    // Assert
    assert_eq!(rig.source.opens_of(1), 8);
}

#[tokio::test]
async fn a_photo_the_server_refused_is_sent_again_when_the_app_is_opened() {
    // Arrange: a small file of the batch path and a large one of the block path.
    let rig = Rig::new(8, 50);
    rig.source.add(1, 2000);
    rig.source.add(2, 3 * 1024 * 1024);
    let kind = ErrorKind::Other;
    rig.api.fail_upload("IMG_1.jpg", SyncError::Io { kind });
    rig.api
        .fail_upload("IMG_2.jpg", SyncError::BlocklistMismatch);
    rig.run(Trigger::MediaChange).await;
    assert_eq!(rig.db.count("failed"), 2);
    rig.api.clear_faults();

    // Act
    rig.run(Trigger::AppOpen).await;

    // Assert
    assert_eq!(rig.db.count("uploaded"), 2);
    assert_eq!(rig.server.file_count(), 2);
}

#[tokio::test]
async fn a_photo_the_phone_has_no_room_to_copy_waits_and_is_uploaded_once_there_is_room() {
    // Arrange
    let rig = Rig::new(8, 50);
    for id in 1..=3 {
        rig.source.add(id, 2000);
    }
    rig.source.set_no_space(1, true);
    rig.source.set_no_space(2, true);

    // Act
    rig.run(Trigger::MediaChange).await;
    let status = rig.core.status().expect("status");

    // Assert
    assert_eq!(
        (status.uploaded, status.pending, status.needs_space),
        (1, 2, 2)
    );
    assert_eq!((status.skipped.failed, status.needs_download), (0, 0));
    assert_eq!(status.last_error, None);

    // Act
    rig.source.set_no_space(1, false);
    rig.source.set_no_space(2, false);
    rig.run(Trigger::MediaChange).await;
    let status = rig.core.status().expect("status");

    // Assert
    assert_eq!(
        (status.uploaded, status.pending, status.needs_space),
        (3, 0, 0)
    );
}
