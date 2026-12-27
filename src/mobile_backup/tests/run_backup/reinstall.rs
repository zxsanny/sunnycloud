//! AZ-3998: after a reinstall the checkpoint is empty and the photos are still on the server (AC-46), and an edited
//! photo is a new file that names its original.

use std::collections::BTreeMap;
use std::sync::Arc;

use mobile_backup::{BackupApi, BackupOutcome, Trigger};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::run_backup::support::api::hash_of;
use crate::run_backup::support::server::ROOT;
use crate::run_backup::support::{LABEL, Rig};

const LARGE: usize = 2 * 1024 * 1024 + 1;
const SMALL: usize = 1024;

/// Name and node of every file on the server.
fn files(rig: &Rig) -> BTreeMap<String, Uuid> {
    let state = rig.server.state();
    let files = state.files.values();
    files.map(|file| (file.name.clone(), file.node)).collect()
}

fn upload_name(rig: &Rig, asset_id: i64) -> String {
    let row = rig.db.asset(asset_id).expect("row");
    row.upload_name.expect("a stored upload name")
}

fn attempts(rig: &Rig) -> Vec<String> {
    let record = rig.api.record();
    record
        .attempts
        .iter()
        .map(|(name, _)| name.clone())
        .collect()
}

fn meta_of(rig: &Rig, name: &str) -> Value {
    let record = rig.api.record();
    let small = record.commits.iter().flat_map(|commit| &commit.entries);
    let mut metas = small
        .map(|entry| (entry.name.clone(), entry.client_meta.clone()))
        .chain(
            record
                .large
                .iter()
                .map(|call| (call.name.clone(), call.meta.clone())),
        );
    let found = metas.find(|(found, _)| found == name);
    found.and_then(|(_, meta)| meta).expect("client_meta")
}

fn revision(rig: &Rig, asset_id: i64) -> String {
    let row = rig.db.asset(asset_id).expect("row");
    Uuid::from_slice(&row.revision_id.expect("a revision"))
        .expect("an id")
        .to_string()
}

#[tokio::test]
async fn a_reinstalled_app_links_every_photo_to_its_file_and_sends_nothing() {
    // Arrange: two photos of one name, one large video.
    let old = Rig::new(8, 50);
    old.source.add_named(101, SMALL, "IMG_0001.jpg");
    old.source.add_named(202, SMALL, "IMG_0001.jpg");
    old.source.add_named(303, LARGE, "VID_0001.mp4");
    for id in 1..=20 {
        old.source.add(id, SMALL);
    }
    old.run(Trigger::FirstSync).await;
    let (before, revisions) = (files(&old), [101, 202, 303].map(|id| revision(&old, id)));

    // Act
    let new = old.second_process();
    let outcome = new.run(Trigger::FirstSync).await;

    // Assert
    assert_eq!(outcome, BackupOutcome::Completed);
    assert_eq!((attempts(&new), files(&new)), (vec![], before));
    assert_eq!(new.db.count("uploaded"), 23);
    assert_eq!([101, 202, 303].map(|id| revision(&new, id)), revisions);
    assert_eq!(
        [101, 202, 303].map(|id| upload_name(&new, id)),
        ["IMG_0001.jpg", "IMG_0001 (202).jpg", "VID_0001.mp4"]
    );
    assert_eq!(new.api.record().lookups, 0, "the listing is of this run");
}

#[tokio::test]
async fn photos_that_changed_or_came_while_the_app_was_gone_are_uploaded_under_free_names() {
    // Arrange
    let old = Rig::new(8, 50);
    old.source.add_named(1, SMALL, "a.jpg");
    old.source.add_named(2, SMALL, "b.jpg");
    old.run(Trigger::FirstSync).await;
    let before = files(&old);
    old.source.edit(1);
    old.source.add_named(3, SMALL, "b.jpg");

    // Act
    let new = old.second_process();
    new.run(Trigger::FirstSync).await;

    // Assert
    let after = files(&new);
    assert_eq!(attempts(&new), ["a (1).jpg", "b (3).jpg"]);
    assert_eq!(after.len(), 4);
    assert!(
        before
            .iter()
            .all(|(name, node)| after.get(name) == Some(node))
    );
}

#[tokio::test]
async fn a_photo_shared_later_is_linked_only_while_its_file_is_still_on_the_server() {
    // Arrange: the new install first sees one photo, and the user deletes a file on the web before sharing the rest.
    let old = Rig::new(8, 50);
    for id in 1..=3 {
        old.source.add(id, SMALL);
    }
    old.run(Trigger::FirstSync).await;
    old.source.withdraw(2);
    old.source.withdraw(3);
    let new = old.second_process();
    new.run(Trigger::FirstSync).await;
    let lists = new.api.record().lists;
    new.server.delete_file("IMG_3.jpg");

    // Act
    new.source.grant_keeping_token(2);
    new.source.grant_keeping_token(3);
    new.run(Trigger::CatchUp).await;

    // Assert
    assert_eq!(attempts(&new).len(), 1, "{:?}", attempts(&new));
    let third = hash_of(&new.source.bytes_of(3));
    assert_eq!(new.server.lookup(&third).len(), 1);
    assert_eq!((new.server.file_count(), new.db.count("uploaded")), (3, 3));
    let record = new.api.record();
    // Two listings find the folder the upload goes to; the camera folder itself is not listed again.
    assert_eq!((record.lists, record.lookups), (lists + 2, 2));
}

#[tokio::test]
async fn a_listing_that_was_cut_off_is_read_again_by_the_next_run() {
    // Arrange
    let old = Rig::new(8, 50);
    for id in 1..=5 {
        old.source.add(id, SMALL);
    }
    old.run(Trigger::FirstSync).await;
    old.server.state().page_size = Some(2);
    let mut new = old.second_process();
    let api = Arc::downgrade(&new.api);
    new.api.on_call(move |call| {
        // The second page of the camera folder: after the batches, the root and the two folders above it.
        if call == 6 {
            api.upgrade().expect("the api").cancel();
        }
    });

    // Act
    let cut = new.run(Trigger::FirstSync).await;
    let found = new.db.states().len();
    new.restart();
    new.run(Trigger::CatchUp).await;

    // Assert
    assert_eq!((cut, found), (BackupOutcome::Partial { remaining: 0 }, 0));
    assert_eq!((attempts(&new), new.db.count("uploaded")), (vec![], 5));
    assert_eq!(
        new.api.record().lists,
        5,
        "three pages of the camera folder again"
    );
}

#[tokio::test]
async fn the_same_photo_of_another_device_is_not_taken_for_this_ones() {
    // Arrange
    let rig = Rig::new(8, 50);
    rig.source.add_named(1, SMALL, "a.jpg");
    let hash = hash_of(&rig.source.bytes_of(1));
    let camera = rig
        .server
        .create_folder(ROOT, "Camera Uploads")
        .expect("folder")
        .node_id;
    for label in ["Other phone", LABEL] {
        rig.server.create_folder(camera, label).expect("folder");
    }
    let other = rig
        .server
        .state()
        .folder_named(camera, "Other phone")
        .expect("folder");
    let copy = rig.server.new_file(other, "a.jpg", hash);
    rig.server.commit_file(Uuid::from_u128(7), copy);

    // Act
    rig.run(Trigger::FirstSync).await;

    // Assert
    assert_eq!(attempts(&rig), ["a.jpg"]);
    assert_eq!(rig.server.file_count(), 2);
}

#[tokio::test]
async fn every_edit_is_a_new_file_that_names_the_first_original() {
    // Arrange
    let rig = Rig::new(8, 50);
    rig.source.add_named(1, SMALL, "small.jpg");
    rig.source.add_named(2, LARGE, "large.mp4");
    rig.source.add_named(3, SMALL, "small (edited 2).jpg");
    rig.run(Trigger::FirstSync).await;
    let originals = [1, 2].map(|id| revision(&rig, id));
    let device = meta_of(&rig, "small.jpg")["device"].clone();

    // Act: the second edit of the small one is listed again before it could be uploaded.
    rig.source.edit(1);
    rig.source.edit(2);
    rig.run(Trigger::MediaChange).await;
    rig.source.edit(1);
    rig.api.quota_after(0);
    rig.run(Trigger::MediaChange).await;
    rig.source.touch(1);
    rig.api.raise_quota();
    rig.run(Trigger::MediaChange).await;

    // Assert
    let names: Vec<String> = files(&rig).into_keys().collect();
    assert_eq!(
        names,
        [
            "large (edited).mp4",
            "large.mp4",
            "small (edited 2).jpg",
            "small (edited 3).jpg",
            "small (edited).jpg",
            "small.jpg",
        ]
    );
    assert_eq!(
        meta_of(&rig, "small.jpg"),
        json!({ "device": device, "asset_id": "1" })
    );
    for (name, id, original) in [
        ("small (edited).jpg", "1", &originals[0]),
        ("small (edited 3).jpg", "1", &originals[0]),
        ("large (edited).mp4", "2", &originals[1]),
    ] {
        let linked = json!({ "device": device, "asset_id": id, "original": original });
        assert_eq!(meta_of(&rig, name), linked, "{name}");
    }
}
