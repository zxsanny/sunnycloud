//! AZ-4670 (AC-86): the limits and clean-ups of uploads when several people send into one tree: limits count for
//! each person, the storage is the owner's, and an expired row goes without the rows of others under the same key.

use std::sync::Arc;
use std::time::Duration;

use contracts::{ByteStream, Janitor, StartUploadOutcome, UploadError, UploadService};
use sc_clock::Clock;
use sunnycloud_transfer::{ReceiptJanitor, TransferConfig};
use uuid::Uuid;

use crate::transfer::batch_support::{StagedFile, batch, entry};
use crate::transfer::put_support::content;
use crate::transfer::shared_support::Shared;
use crate::transfer::stage_support::stalled;
use crate::transfer::start_support::{MIB, TTL, request, started, transfer_config};

fn staged(name: &str) -> StagedFile {
    StagedFile {
        key: Uuid::new_v4(),
        name: name.to_owned(),
        data: name.as_bytes().to_vec(),
    }
}

#[tokio::test]
async fn one_person_at_the_limit_of_open_uploads_does_not_stop_the_others() {
    // Arrange
    let world = Shared::with_config(TransferConfig {
        max_open_sessions: 1,
        max_staged: 1,
        ..transfer_config()
    })
    .await;
    let start = |key: &str| request(world.folder, key, 3 * MIB, key);
    started(world.start(&world.mia, start("mia-1")).await);
    world.stage(&world.mia, &staged("m1")).await.expect("first");

    // Act
    let upload = world.start(&world.mia, start("mia-2")).await;
    let file = world.stage(&world.mia, &staged("m2")).await;
    let of_noah = world.start(&world.noah, start("noah")).await;
    let file_of_noah = world.stage(&world.noah, &staged("n")).await;
    let of_owner = world.rig.start(start("owner")).await;
    let file_of_owner = world.rig.stage(Uuid::new_v4(), b"o").await;

    // Assert
    assert!(
        matches!(upload, Err(UploadError::SessionCapReached)),
        "{upload:?}"
    );
    assert!(
        matches!(file, Err(UploadError::StagedCapReached)),
        "{file:?}"
    );
    started(of_noah);
    started(of_owner);
    file_of_noah.expect("Noah's file");
    file_of_owner.expect("the owner's file");
    world.finish().await;
}

#[tokio::test]
async fn one_person_at_the_limit_of_parallel_blocks_does_not_stop_the_owner() {
    // Arrange: one block at a time; Mia's first block never ends.
    let world = Shared::with_config(TransferConfig {
        max_inflight_blocks_per_account: 1,
        ..transfer_config()
    })
    .await;
    let upload = world
        .upload(&world.mia, "m.bin", "m", content(7, 3 * MIB as usize), None)
        .await;
    let (body, reading) = stalled();
    let block: ByteStream = body;
    let (uploads, mia, id) = (Arc::clone(&world.uploads), world.mia, upload.id);
    let (hash, length) = (upload.hash(0), upload.block(0).len() as u64);
    let lane = tokio::spawn(async move {
        use contracts::SharedUploads;
        uploads.put_block(&mia, id, 0, hash, block, length).await
    });
    reading.notified().await;

    // Act
    let second = world.put(&world.mia, &upload, 1).await;
    let of_owner = world.rig.stage(Uuid::new_v4(), b"owner").await;

    // Assert
    assert!(matches!(second, Err(UploadError::Overloaded)), "{second:?}");
    of_owner.expect("the owner's file");
    lane.abort();
    lane.await.expect_err("the block was cut off");
    world.finish().await;
}

#[tokio::test]
async fn starts_of_several_people_at_once_never_reserve_more_than_the_owner_has() {
    // Arrange: room for two files of 4 MiB, and nine starts.
    let world = Shared::new().await;
    let size = 4 * MIB;
    let limit = world.rig.used().await + 10 * MIB;
    world
        .rig
        .exec(&format!(
            "UPDATE quota SET limit_bytes = {limit} WHERE account_id = '{}'",
            world.rig.account
        ))
        .await;

    // Act
    let mut starts = Vec::new();
    for index in 0..9 {
        let key = format!("q-{index}");
        let start = request(world.folder, &key, size, &key);
        let (uploads, service) = (Arc::clone(&world.uploads), Arc::clone(&world.rig.service));
        let (scope, owner) = ([world.mia, world.noah][index % 2], world.rig.account);
        starts.push(tokio::spawn(async move {
            use contracts::SharedUploads;
            if index % 3 == 0 {
                UploadService::start_upload(service.as_ref(), owner, start).await
            } else {
                uploads.start_upload(&scope, start).await
            }
        }));
    }
    let mut admitted = 0;
    let mut refused = Vec::new();
    for start in starts {
        match start.await.expect("start task") {
            Ok(StartUploadOutcome::Started(_)) => admitted += 1,
            Ok(other) => panic!("unexpected outcome {other:?}"),
            Err(error) => refused.push(error),
        }
    }

    // Assert
    assert_eq!(admitted, 2);
    assert!(
        refused
            .iter()
            .all(|error| matches!(error, UploadError::QuotaExceeded)),
        "{refused:?}"
    );
    assert_eq!(world.rig.reserved().await, 2 * size);
    world.finish().await;
}

#[tokio::test]
async fn an_expired_upload_is_started_anew_and_the_others_under_its_key_stay() {
    // Arrange: with the same keys, Noah starts just before Mia and the owner half a lifetime after her.
    let world = Shared::new().await;
    let start = |key: &str| request(world.folder, "x.bin", 3 * MIB, key);
    let file = staged("same.txt");
    started(world.start(&world.noah, start("k")).await);
    world.stage(&world.noah, &file).await.expect("Noah's file");
    world.rig.clock.tick(Duration::from_secs(1));
    let expired = started(world.start(&world.mia, start("k")).await).upload_id;
    world.stage(&world.mia, &file).await.expect("Mia's file");
    world.rig.clock.tick(TTL / 2);
    let own = started(world.rig.start(start("k")).await).upload_id;
    world.rig.stage_for(world.rig.account, &file).await;
    world.rig.clock.tick(TTL / 2 + Duration::from_secs(1));
    let before = (world.rig.reserved().await, world.rig.sessions().await);

    // Act: a start that removes somebody else's upload never gets past Mia's own.
    let again = async {
        let anew = started(world.start(&world.mia, start("k")).await).upload_id;
        world.stage(&world.mia, &file).await.expect("staged anew");
        anew
    };
    let anew = tokio::time::timeout(Duration::from_secs(60), again)
        .await
        .expect("Mia's expired upload is removed");

    // Assert
    assert_ne!(anew, expired);
    let service: &dyn UploadService = world.rig.service.as_ref();
    service
        .get_upload(world.rig.account, own)
        .await
        .expect("the owner's upload is still open");
    assert_eq!(
        (world.rig.reserved().await, world.rig.sessions().await),
        before
    );
    world.finish().await;
}

#[tokio::test]
async fn an_old_result_is_deleted_and_the_owners_newer_one_with_its_commit_id_stays() {
    // Arrange
    let ttl = Duration::from_secs(3600);
    let world = Shared::with_config(TransferConfig {
        commit_receipt_ttl: ttl,
        ..transfer_config()
    })
    .await;
    let (commit_id, theirs, own) = (Uuid::new_v4(), staged("m.txt"), staged("o.txt"));
    world.stage(&world.mia, &theirs).await.expect("Mia's file");
    world
        .commit_batch(
            &world.mia,
            batch(commit_id, vec![entry(&theirs, world.folder)]),
        )
        .await
        .expect("Mia's batch");
    world.rig.clock.tick(ttl);
    world.rig.stage_for(world.rig.account, &own).await;
    let request = batch(commit_id, vec![entry(&own, world.folder)]);
    let result = world
        .rig
        .commit_batch(request.clone())
        .await
        .expect("the owner's batch");
    world.rig.clock.tick(Duration::from_secs(1));
    let janitor = ReceiptJanitor::new(Arc::clone(&world.rig.service));

    // Act
    let cycle = janitor
        .run_cycle(world.rig.clock.now_utc())
        .await
        .expect("cycle");

    // Assert
    assert_eq!(cycle.processed, 1);
    assert_eq!(
        world.rig.commit_batch(request).await.expect("repeat"),
        result
    );
    drop(janitor);
    world.finish().await;
}
