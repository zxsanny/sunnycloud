//! AZ-4788 (AC-101, ADR-027): the limits of an upload link when visitors send at once, and how it ends.

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    CommitServiceError, Janitor, LinkUploadOutcome, LinkUploads, PublicShareError, UploadError,
};
use sc_clock::Clock;
use sunnycloud_transfer::{SessionReaper, TransferConfig};
use uuid::Uuid;

use crate::transfer::link_support::{DAY, Inbox, ROOM, commit, small, start};
use crate::transfer::put_support::content;
use crate::transfer::start_support::{MIB, started, transfer_config};

#[tokio::test]
async fn visitors_at_once_never_send_more_than_the_link_takes() {
    // Arrange: room for two files of 4 MiB, and eight starts.
    let size = 4 * MIB;
    let inbox = Inbox::new(2 * size + MIB).await;
    let scope = inbox.scope().await;

    // Act
    let mut starts = Vec::new();
    for index in 0..8 {
        let (uploads, scope) = (Arc::clone(&inbox.uploads), scope.clone());
        starts.push(tokio::spawn(async move {
            let request = start(&format!("{index}.bin"), size, Uuid::new_v4());
            uploads.start_upload(&scope, request).await
        }));
    }
    let mut admitted = 0;
    let mut refused = Vec::new();
    for start in starts {
        match start.await.expect("start task") {
            Ok(LinkUploadOutcome::Started(_)) => admitted += 1,
            Ok(other) => panic!("unexpected {other:?}"),
            Err(error) => refused.push(error),
        }
    }

    // Assert
    assert_eq!(admitted, 2);
    assert!(
        refused
            .iter()
            .all(|error| matches!(error, UploadError::LinkFull)),
        "{refused:?}"
    );
    assert_eq!(inbox.rig.reserved().await, 2 * size);
    inbox.finish().await;
}

#[tokio::test]
async fn received_bytes_and_files_stay_counted() {
    // Arrange: 3 bytes in all; and a second round with one file left of 10,000.
    let inbox = Inbox::new(3).await;
    let scope = inbox.scope().await;
    let (first, second) = (small("a", b"aa"), small("b", b"bb"));
    inbox.stage(&scope, &first).await.expect("fits");
    inbox
        .commit_batch(&scope, Uuid::new_v4(), &[&first])
        .await
        .expect("received");

    // Act
    let over = inbox.stage(&scope, &second).await;
    let last_byte = inbox.stage(&scope, &small("c", b"c")).await;
    let empty_beside_it = inbox.stage(&scope, &small("d", b"")).await;
    inbox
        .rig
        .exec("UPDATE share_links SET received_files = 9998")
        .await;
    let files_full = inbox.stage(&scope, &small("e", b"")).await;

    // Assert
    assert!(matches!(over, Err(UploadError::LinkFull)), "{over:?}");
    last_byte.expect("the last byte fits");
    empty_beside_it.expect("an empty file needs no bytes");
    assert!(
        matches!(files_full, Err(UploadError::LinkFull)),
        "{files_full:?}"
    );
    inbox.finish().await;
}

#[tokio::test]
async fn a_revoke_stops_running_uploads_and_frees_their_space() {
    // Arrange
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let upload = inbox
        .upload(&scope, "a.bin", content(7, 5 * MIB as usize))
        .await;
    inbox.put(&scope, &upload, 0).await.expect("block 0");
    let file = small("s", b"s");
    inbox.stage(&scope, &file).await.expect("staged");
    let own = inbox
        .rig
        .upload_bytes("own.bin", "own", content(8, 3 * MIB as usize))
        .await;

    // Act: the later calls carry the scope of a request that read the link just before.
    inbox.revoke().await;
    let opened = inbox.scope_of(&inbox.link).await;
    let refused = inbox.start(&scope, "b", 1, Uuid::new_v4()).await;
    let staged = inbox.stage(&scope, &small("t", b"t")).await;
    let batch = inbox.commit_batch(&scope, Uuid::new_v4(), &[&file]).await;
    let committed = inbox.commit(&scope, &upload, "a.bin").await;
    let now = inbox.rig.clock.now_utc();
    SessionReaper::new(Arc::clone(&inbox.rig.service))
        .run_cycle(now)
        .await
        .expect("reaper cycle");

    // Assert
    assert!(
        matches!(opened, Err(PublicShareError::NotFound)),
        "{opened:?}"
    );
    assert!(matches!(refused, Err(UploadError::NotFound)), "{refused:?}");
    assert!(matches!(staged, Err(UploadError::NotFound)), "{staged:?}");
    assert!(batch.is_err(), "{batch:?}");
    assert!(committed.is_err(), "{committed:?}");
    assert_eq!(inbox.rig.reserved().await, 3 * MIB, "the owner's own stays");
    assert!(inbox.rig.has_session(own.id).await);
    assert_eq!(inbox.names().await, vec!["f.txt".to_owned()]);
    inbox.finish().await;
}

#[tokio::test]
async fn progress_saved_across_a_revoke_does_not_open_the_upload_again() {
    // Arrange: an unsaved block, and a flush that read its clock just before the revoke.
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let upload = inbox
        .upload(&scope, "a.bin", content(7, 5 * MIB as usize))
        .await;
    inbox.put(&scope, &upload, 0).await.expect("block 0");
    let before = inbox.rig.clock.now_utc();
    inbox.rig.clock.tick(Duration::from_secs(1));
    inbox.revoke().await;

    // Act
    inbox.rig.service.flush_all(before).await.expect("flush");
    SessionReaper::new(Arc::clone(&inbox.rig.service))
        .run_cycle(inbox.rig.clock.now_utc())
        .await
        .expect("reaper cycle");

    // Assert
    assert_eq!(inbox.rig.reserved().await, 0);
    inbox.finish().await;
}

#[tokio::test]
async fn a_revoke_just_before_the_file_is_saved_wins() {
    // Arrange: the commit has checked everything and stands before the tree's transaction.
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let upload = inbox
        .upload(&scope, "a.bin", content(9, 3 * MIB as usize))
        .await;
    inbox.send_all(&scope, &upload).await;
    let (reached, resume) = inbox.rig.commit.pause_next();
    let running = {
        let (uploads, scope) = (Arc::clone(&inbox.uploads), scope.clone());
        let request = commit(&upload, "a.bin");
        tokio::spawn(async move { uploads.commit_upload(&scope, request).await })
    };
    reached.await.expect("the commit reached the tree");

    // Act
    inbox.revoke().await;
    resume.send(()).expect("resume");
    let committed = running.await.expect("commit task");

    // Assert
    assert!(
        matches!(committed, Err(CommitServiceError::NotFound)),
        "{committed:?}"
    );
    assert_eq!(inbox.names().await, vec!["f.txt".to_owned()]);
    assert_eq!(inbox.files_of_link().await, 0);
    inbox.finish().await;
}

#[tokio::test]
async fn nothing_outlives_the_expiry_of_the_link() {
    // Arrange: an upload that starts an hour before the link ends.
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    inbox.rig.clock.tick(DAY - Duration::from_secs(3600));
    let upload = inbox
        .upload(&scope, "a.bin", content(10, 5 * MIB as usize))
        .await;
    inbox.put(&scope, &upload, 0).await.expect("block 0");
    let file = small("s", b"s");
    inbox.stage(&scope, &file).await.expect("staged");

    // Act
    inbox.rig.clock.tick(Duration::from_secs(3600));
    let opened = inbox.scope_of(&inbox.link).await;
    let refused = inbox.start(&scope, "b", 1, Uuid::new_v4()).await;
    let batch = inbox.commit_batch(&scope, Uuid::new_v4(), &[&file]).await;
    let now = inbox.rig.clock.now_utc();
    SessionReaper::new(Arc::clone(&inbox.rig.service))
        .run_cycle(now)
        .await
        .expect("reaper cycle");

    // Assert
    assert!(
        matches!(opened, Err(PublicShareError::NotFound)),
        "{opened:?}"
    );
    assert!(matches!(refused, Err(UploadError::NotFound)), "{refused:?}");
    assert!(batch.is_err(), "{batch:?}");
    assert_eq!(inbox.rig.reserved().await, 0);
    assert_eq!(inbox.names().await, vec!["f.txt".to_owned()]);
    inbox.finish().await;
}

#[tokio::test]
async fn a_link_at_its_limit_of_open_uploads_does_not_stop_the_owner() {
    // Arrange
    let config = TransferConfig {
        max_open_sessions: 1,
        max_staged: 1,
        ..transfer_config()
    };
    let inbox = Inbox::with_config(config, ROOM).await;
    let scope = inbox.scope().await;
    inbox
        .upload(&scope, "a.bin", content(11, 3 * MIB as usize))
        .await;
    inbox.stage(&scope, &small("s", b"s")).await.expect("first");

    // Act
    let second = inbox.start(&scope, "b", 3 * MIB, Uuid::new_v4()).await;
    let second_small = inbox.stage(&scope, &small("t", b"t")).await;
    let own = crate::transfer::start_support::request(inbox.rig.root, "own", 3 * MIB, "own");
    let of_owner = inbox.rig.start(own).await;
    let small_of_owner = inbox.rig.stage(Uuid::new_v4(), b"o").await;

    // Assert
    assert!(
        matches!(second, Err(UploadError::SessionCapReached)),
        "{second:?}"
    );
    assert!(
        matches!(second_small, Err(UploadError::StagedCapReached)),
        "{second_small:?}"
    );
    started(of_owner);
    small_of_owner.expect("the owner's file");
    inbox.finish().await;
}
