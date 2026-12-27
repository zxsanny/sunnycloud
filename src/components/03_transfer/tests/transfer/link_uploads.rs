//! AZ-4788 (AC-101, ADR-027): what a visitor of an upload link gets done and what stays closed to them.

use contracts::{CommitServiceError, LinkUploadOutcome, LinkUploads, UploadError};
use uuid::Uuid;

use crate::transfer::link_support::{DAY, Inbox, ROOM, VISITOR, small};
use crate::transfer::put_support::content;
use crate::transfer::start_support::{MIB, Rig};

#[tokio::test]
async fn files_arrive_beside_the_owners_and_are_marked_counted_and_audited() {
    // Arrange
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let used = inbox.rig.used().await;
    let large = content(1, 5 * MIB as usize);
    let (taken, empty) = (small("f.txt", b"a visitor's"), small("empty", b""));

    // Act
    let upload = inbox.upload(&scope, "film.mov", large.clone()).await;
    inbox.send_all(&scope, &upload).await;
    inbox
        .commit(&scope, &upload, "film.mov")
        .await
        .expect("received");
    let repeat = inbox.commit(&scope, &upload, "film.mov").await;
    for file in [&taken, &empty] {
        inbox.stage(&scope, file).await.expect("staged");
    }
    let id = Uuid::new_v4();
    let first = inbox.commit_batch(&scope, id, &[&taken, &empty]).await;
    let again = inbox.commit_batch(&scope, id, &[&taken, &empty]).await;

    // Assert
    assert!(
        matches!(repeat, Err(CommitServiceError::UploadNotFound)),
        "{repeat:?}"
    );
    assert_eq!(first.expect("batch"), vec![Ok(()), Ok(())]);
    assert_eq!(again.expect("replay"), vec![Ok(()), Ok(())]);
    let names = inbox.names().await;
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(names.contains(&"f.txt".to_owned()) && names.contains(&"film.mov".to_owned()));
    let owners = inbox
        .rig
        .count(&format!(
            "SELECT count(*) FROM revisions r JOIN nodes n ON n.current_revision_id = r.id \
             WHERE n.id = '{}' AND n.name = 'f.txt' AND r.upload_link_id IS NULL",
            inbox.file
        ))
        .await;
    assert_eq!(owners, 1, "the owner's file is as it was");
    let bytes = large.len() as i64 + 11;
    assert_eq!(inbox.received().await, (bytes, 3));
    assert_eq!(inbox.rig.used().await, used + bytes);
    assert_eq!(inbox.rig.reserved().await, 0);
    assert_eq!(inbox.files_of_link().await, 3);
    let audited = inbox
        .rig
        .count(&format!(
            "SELECT count(DISTINCT detail->>'node_id') FROM audit_log \
             WHERE event = 'file_received' AND subject_id = '{}' AND host(ip) = '{VISITOR}'",
            inbox.link.id
        ))
        .await;
    assert_eq!(audited, 3, "one event for each file");
    inbox.finish().await;
}

#[tokio::test]
async fn no_answer_tells_what_the_owner_has_or_opens_an_upload_of_another() {
    // Arrange: an upload of the owner, and one through a second link on the same folder.
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let other_link = contracts::ShareService::create(
        &inbox.shares,
        inbox.rig.account,
        inbox.folder,
        Some(DAY),
        None,
        Some(ROOM),
    )
    .await
    .expect("second link");
    let other = inbox.scope_of(&other_link).await.expect("second scope");
    let of_owner = inbox
        .rig
        .upload_bytes("own.bin", "own", content(2, 3 * MIB as usize))
        .await;
    let of_other = inbox
        .upload(&other, "other.bin", content(3, 3 * MIB as usize))
        .await;
    let mut unknown = inbox
        .upload(&other, "x.bin", content(4, 3 * MIB as usize))
        .await;
    unknown.id = Uuid::new_v4();

    // Act
    let mut answers = Vec::new();
    for upload in [&of_owner, &of_other, &unknown] {
        answers.push(format!(
            "{:?} {:?} {:?} {:?}",
            inbox.uploads.get_upload(&scope, upload.id).await,
            inbox.put(&scope, upload, 0).await,
            inbox.commit(&scope, upload, "stolen.bin").await,
            inbox.uploads.abort_upload(&scope, upload.id).await,
        ));
    }
    // The bytes of the owner's file, under its name.
    let known = inbox
        .start(&scope, "f.txt", b"the owner's".len() as i64, Uuid::new_v4())
        .await;
    inbox
        .rig
        .exec(&format!(
            "UPDATE quota SET limit_bytes = 0 WHERE account_id = '{}'",
            inbox.rig.account
        ))
        .await;
    let full = inbox.start(&scope, "a", 3 * MIB, Uuid::new_v4()).await;
    let full_small = inbox.stage(&scope, &small("b", b"b")).await;

    // Assert
    assert_eq!(answers[0], answers[2]);
    assert_eq!(answers[1], answers[2]);
    assert!(
        !answers[2].contains("Ok("),
        "nothing succeeds: {}",
        answers[2]
    );
    assert!(inbox.rig.has_session(of_owner.id).await);
    assert!(inbox.rig.has_session(of_other.id).await);
    assert!(
        matches!(known, Ok(LinkUploadOutcome::Started(_))),
        "{known:?}"
    );
    assert!(matches!(full, Err(UploadError::CannotReceive)), "{full:?}");
    assert!(
        matches!(full_small, Err(UploadError::CannotReceive)),
        "{full_small:?}"
    );
    inbox.finish().await;
}

#[tokio::test]
async fn an_upload_goes_on_after_a_break_and_a_finished_one_is_only_received() {
    // Arrange
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let key = Uuid::new_v4();
    let data = content(5, 4 * MIB as usize);
    let size = data.len() as i64;
    let Ok(LinkUploadOutcome::Started(first)) = inbox.start(&scope, "a.bin", size, key).await
    else {
        panic!("expected a session");
    };
    let blob = inbox.rig.blob_of(first.upload_id).await;
    let upload = crate::transfer::put_support::Upload {
        id: first.upload_id,
        blob,
        data,
    };
    inbox.put(&scope, &upload, 0).await.expect("block 0");

    // Act
    let resumed = inbox.start(&scope, "a.bin", size, key).await;
    let state = inbox.uploads.get_upload(&scope, upload.id).await;
    inbox.put(&scope, &upload, 1).await.expect("block 1");
    inbox
        .commit(&scope, &upload, "a.bin")
        .await
        .expect("received");
    let finished = inbox.start(&scope, "a.bin", size, key).await;

    // Assert
    let Ok(LinkUploadOutcome::Started(resumed)) = resumed else {
        panic!("expected the same session, got {resumed:?}");
    };
    assert_eq!(resumed.upload_id, first.upload_id);
    assert_eq!(state.expect("state").need_blocks, vec![1]);
    assert!(
        matches!(finished, Ok(LinkUploadOutcome::Received)),
        "{finished:?}"
    );
    assert_eq!(inbox.received().await, (size, 1));
    inbox.finish().await;
}

#[tokio::test]
async fn a_deleted_folder_takes_nothing_more() {
    // Arrange
    let inbox = Inbox::new(ROOM).await;
    let scope = inbox.scope().await;
    let upload = inbox
        .upload(&scope, "a.bin", content(6, 3 * MIB as usize))
        .await;
    inbox.send_all(&scope, &upload).await;
    let file = small("s", b"s");
    inbox.stage(&scope, &file).await.expect("staged");
    delete_folder(&inbox.rig, inbox.folder).await;

    // Act: the scope of a request that read the link just before.
    let opened = inbox.scope_of(&inbox.link).await;
    let started = inbox.start(&scope, "b", MIB, Uuid::new_v4()).await;
    let committed = inbox.commit(&scope, &upload, "a.bin").await;
    let batch = inbox.commit_batch(&scope, Uuid::new_v4(), &[&file]).await;

    // Assert
    assert!(
        matches!(opened, Err(contracts::PublicShareError::NotFound)),
        "{opened:?}"
    );
    assert!(matches!(started, Err(UploadError::NotFound)), "{started:?}");
    assert!(
        matches!(committed, Err(CommitServiceError::NotFound)),
        "{committed:?}"
    );
    assert!(
        !matches!(&batch, Ok(entries) if entries.contains(&Ok(()))),
        "{batch:?}"
    );
    assert_eq!(inbox.received().await, (0, 0));
    assert_eq!(inbox.files_of_link().await, 0);
    inbox.finish().await;
}

async fn delete_folder(rig: &Rig, folder: Uuid) {
    rig.commit
        .tree()
        .delete_node(rig.account, folder, None)
        .await
        .expect("delete the folder");
}
