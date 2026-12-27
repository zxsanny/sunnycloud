//! The additions for PhotoKit (18 §4, D40): the resources of one photo are separate files linked by a group, and an
//! original that is still in iCloud stays pending.

use mobile_backup::{BackupOutcome, Trigger};
use serde_json::Value;
use sync_core::SyncError;

use crate::run_backup::support::Rig;

fn meta_of(rig: &Rig, name: &str) -> Value {
    let calls = rig.api.record();
    calls
        .commits
        .iter()
        .flat_map(|commit| &commit.entries)
        .map(|entry| (entry.name.clone(), entry.client_meta.clone()))
        .chain(
            calls
                .large
                .iter()
                .map(|call| (call.name.clone(), call.meta.clone())),
        )
        .find(|(found, _)| found == name)
        .and_then(|(_, meta)| meta)
        .expect("client_meta")
}

#[tokio::test]
async fn the_resources_of_a_live_photo_are_two_files_with_one_group_and_their_roles() {
    // Arrange: a small still and a video that goes through the block upload, and a plain photo.
    let mut rig = Rig::new(8, 50);
    let group = "9F98-EC35/L0/001";
    rig.source
        .add_resource(1, 3000, "IMG_0001.HEIC", group, "photo");
    rig.source
        .add_resource(2, 3 * 1024 * 1024, "IMG_0001.MOV", group, "live_video");
    rig.source.add(3, 3000);

    // Act
    rig.run(Trigger::MediaChange).await;

    // Assert
    assert_eq!(rig.server.file_count(), 3);
    for (name, role) in [("IMG_0001.HEIC", "photo"), ("IMG_0001.MOV", "live_video")] {
        let meta = meta_of(&rig, name);
        assert_eq!(meta["group"], group, "{name}");
        assert_eq!(meta["role"], role, "{name}");
    }
    let plain = meta_of(&rig, "IMG_3.jpg");
    assert_eq!((plain.get("group"), plain.get("role")), (None, None));
    rig.restart();
    assert_eq!(
        rig.db.resource(2),
        (Some(group.to_owned()), Some(format!("{group}/live_video")))
    );
    assert_eq!(rig.db.resource(3), (None, None));
}

#[tokio::test]
async fn an_original_still_in_icloud_stays_pending_and_is_tried_once_per_run() {
    // Arrange
    let rig = Rig::new(8, 50);
    for id in 1..=30 {
        rig.source.add(id, 2000);
    }
    for id in 1..=20 {
        rig.source.set_in_cloud(id, true);
    }

    // Act
    let outcome = rig.run(Trigger::MediaChange).await;
    let status = rig.core.status().expect("status");

    // Assert
    assert_eq!(outcome, BackupOutcome::Completed);
    assert_eq!(rig.server.file_count(), 10);
    assert_eq!(
        (status.uploaded, status.pending, status.needs_download),
        (10, 20, 20)
    );
    assert_eq!(status.visible, status.uploaded + status.pending);
    assert!((1..=20).all(|id| rig.source.opens_of(id) == 1));
    assert_eq!(status.last_error, None);

    // Act: the next run finds five of them downloaded.
    for id in 1..=5 {
        rig.source.set_in_cloud(id, false);
    }
    rig.run(Trigger::MediaChange).await;
    let status = rig.core.status().expect("status");

    // Assert
    assert!((6..=20).all(|id| rig.source.opens_of(id) == 2));
    assert_eq!(
        (status.uploaded, status.pending, status.needs_download),
        (15, 15, 15)
    );
}

#[tokio::test]
async fn a_reinstalled_iphone_links_every_resource_of_a_photo_and_sends_nothing() {
    // Arrange: an edited Live Photo (four files) and another photo whose original has the same name.
    let old = Rig::new(8, 50);
    let group = "9F98-EC35/L0/001";
    let resources = [
        (1, 3000, "IMG_0001.HEIC", group, "photo"),
        (2, 3 * 1024 * 1024, "IMG_0001.MOV", group, "live_video"),
        (3, 2500, "IMG_0001 (edited).HEIC", group, "edited_photo"),
        (
            4,
            2 * 1024 * 1024 + 1,
            "IMG_0001 (edited).MOV",
            group,
            "edited_video",
        ),
        (5, 1500, "IMG_0001.HEIC", "71AA-02BD/L0/001", "photo"),
    ];
    for (id, size, name, group, role) in resources {
        old.source.add_resource(id, size, name, group, role);
    }
    old.run(Trigger::FirstSync).await;
    let before = old.server.file_count();

    // Act
    let new = old.second_process();
    let outcome = new.run(Trigger::FirstSync).await;

    // Assert
    assert_eq!(outcome, BackupOutcome::Completed);
    assert!(new.api.record().attempts.is_empty());
    assert_eq!((before, new.server.file_count()), (5, 5));
    assert_eq!(new.db.count("uploaded"), 5);
    assert_eq!(
        new.db.resource(4),
        (
            Some(group.to_owned()),
            Some(format!("{group}/edited_video"))
        )
    );
}

#[tokio::test]
async fn a_waiting_live_video_is_backed_up_once_its_photo_is_shared_again() {
    // Arrange: the still is uploaded, the video still waits.
    let rig = Rig::new(8, 50);
    let group = "9F98-EC35/L0/001";
    rig.source.set_limited(true);
    rig.source
        .add_resource(1, 3000, "IMG_0001.HEIC", group, "photo");
    rig.run(Trigger::FirstSync).await;
    rig.source
        .add_resource(2, 3000, "IMG_0001.MOV", group, "live_video");
    rig.api
        .fail_upload("IMG_0001.MOV", SyncError::QuotaExceeded);
    rig.run(Trigger::MediaChange).await;
    rig.api.clear_faults();
    rig.source.withdraw(1);
    rig.source.withdraw(2);
    rig.run(Trigger::AppOpen).await;
    assert_eq!(rig.db.asset(1).expect("row").state, "uploaded");
    assert_eq!(rig.db.asset(2).expect("row").state, "skipped_gone");

    // Act
    rig.source.grant_keeping_token(1);
    rig.source.grant_keeping_token(2);
    rig.run(Trigger::MediaChange).await;

    // Assert
    assert_eq!(rig.db.count("uploaded"), 2);
    assert_eq!(rig.server.file_count(), 2);
}
