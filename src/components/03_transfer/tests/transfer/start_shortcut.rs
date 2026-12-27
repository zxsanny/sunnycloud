//! AZ-3734 AC-6 and AC-6b (IT-03-1, `upload_service.md` 1.2.0 § `NothingToSend` rule): a start answers
//! `NothingToSend` with 0 bytes and nothing reserved when the content is already the current revision, or when its
//! key committed within `upload_session_ttl`; every other case of the rule starts a session. Three tests: the
//! cases that answer `NothingToSend` (one rig, one case after the other), the cases that start a session, and the
//! two cases of the TTL and the session cap, which stay apart because the first moves the manual clock and the
//! second counts every row of the table.

use contracts::{StartUpload, StartUploadOutcome};
use uuid::Uuid;

use crate::transfer::start_support::{
    MIB, Rig, close, committed_session, file, hash, node, request, revision, started,
    ticks_past_ttl,
};

fn with_hash(parent: Uuid, name: &str, content: u8) -> StartUpload {
    StartUpload {
        content_hash: Some(hash(content)),
        ..request(parent, name, MIB, "k1")
    }
}

fn nothing_to_send(revision: Uuid) -> StartUploadOutcome {
    StartUploadOutcome::NothingToSend { revision }
}

#[tokio::test]
async fn the_same_hash_at_the_name_a_name_of_another_case_a_base_revision_and_a_committed_key_have_nothing_to_send()
 {
    // Arrange
    let rig = Rig::new().await;
    let mut owner = rig.owner().await;
    let (_, current) = file(&mut owner, rig.account, rig.root, "photo.jpg", &hash(1)).await;
    let (_, cased) = file(&mut owner, rig.account, rig.root, "Case.JPG", &hash(1)).await;
    let (_, moved) = file(&mut owner, rig.account, rig.root, "moved.jpg", &hash(1)).await;
    close(owner).await;
    let base = StartUpload {
        base_revision: Some(moved),
        ..with_hash(rig.root, "photo.jpg", 1)
    };

    // Act
    let same_hash = rig.start(with_hash(rig.root, "photo.jpg", 1)).await;
    let untouched = (rig.reserved().await, rig.sessions().await, rig.files());
    let by_key = rig.start(with_hash(rig.root, "case.jpg", 1)).await;
    let by_base = rig.start(base).await;
    let mut owner = rig.owner().await;
    let (elsewhere, committed) =
        file(&mut owner, rig.account, rig.root, "elsewhere.jpg", &hash(1)).await;
    committed_session(&mut owner, rig.account, "k1", committed).await;
    file(&mut owner, rig.account, rig.root, "current.jpg", &hash(9)).await;
    close(owner).await;
    rig.exec(&format!(
        "UPDATE nodes SET deleted_at = 'epoch'::timestamptz WHERE id = '{elsewhere}'"
    ))
    .await;
    let by_committed_key = rig.start(request(rig.root, "current.jpg", MIB, "k1")).await;
    let after_committed_key = (
        rig.reserved().await,
        rig.sessions().await,
        rig.uploading_blobs().await,
    );

    // Assert
    assert_eq!(
        same_hash.expect("start"),
        nothing_to_send(current),
        "the same hash at the name has nothing to send"
    );
    assert_eq!(
        untouched,
        (0, 0, 0),
        "the same hash at the name reserves nothing"
    );
    assert_eq!(
        by_key.expect("start"),
        nothing_to_send(cased),
        "the name is matched by its key whatever the case"
    );
    assert_eq!(
        by_base.expect("start"),
        nothing_to_send(moved),
        "a base revision matches its own node, not the name"
    );
    assert_eq!(
        by_committed_key.expect("start"),
        nothing_to_send(committed),
        "a committed key answers its revision whatever the name holds now"
    );
    assert_eq!(
        after_committed_key,
        (0, 1, 0),
        "a committed key answers its revision whatever the name holds now"
    );
    rig.finish().await;
}

#[tokio::test]
async fn another_hash_no_hash_a_tombstone_a_folder_no_node_and_a_foreign_or_unknown_base_start_a_session()
 {
    // Arrange
    let rig = Rig::new().await;
    let mut owner = rig.owner().await;
    file(&mut owner, rig.account, rig.root, "another.jpg", &hash(1)).await;
    file(&mut owner, rig.account, rig.root, "nohash.jpg", &hash(1)).await;
    let (gone, _) = file(&mut owner, rig.account, rig.root, "gone.jpg", &hash(1)).await;
    node(&mut owner, rig.account, Some(rig.root), "folder", "album").await;
    let (node_id, current) = file(&mut owner, rig.account, rig.root, "base.jpg", &hash(1)).await;
    let older = revision(&mut owner, rig.account, node_id, &hash(2)).await;
    close(owner).await;
    rig.exec(&format!(
        "UPDATE nodes SET deleted_at = 'epoch'::timestamptz WHERE id = '{gone}'"
    ))
    .await;
    let keyed = |key: &str, start: StartUpload| StartUpload {
        client_key: key.to_owned(),
        ..start
    };
    let base_other_hash = StartUpload {
        base_revision: Some(older),
        ..with_hash(rig.root, "base.jpg", 2)
    };
    let base_unknown = StartUpload {
        base_revision: Some(Uuid::new_v4()),
        ..with_hash(rig.root, "unknown.jpg", 1)
    };

    // Act
    let another = rig
        .start(keyed("another", with_hash(rig.root, "another.jpg", 2)))
        .await;
    let reserved_after_another = rig.reserved().await;
    let no_hash = rig
        .start(request(rig.root, "nohash.jpg", MIB, "nohash"))
        .await;
    let sessions_before = rig.sessions().await;
    let outcomes = [
        rig.start(keyed("tomb", with_hash(rig.root, "gone.jpg", 1)))
            .await,
        rig.start(keyed("folder", with_hash(rig.root, "album", 1)))
            .await,
        rig.start(keyed("none", with_hash(rig.root, "new.jpg", 1)))
            .await,
    ];
    let sessions_after = rig.sessions().await;
    let other_hash = rig.start(keyed("base", base_other_hash)).await;
    let unknown = rig.start(keyed("unknown", base_unknown)).await;

    // Assert
    started(another);
    assert_eq!(
        reserved_after_another, MIB,
        "another hash at the name starts a session"
    );
    started(no_hash);
    for outcome in outcomes {
        started(outcome);
    }
    assert_eq!(
        sessions_after - sessions_before,
        3,
        "a tombstoned file, a folder or no node at the name starts a session"
    );
    assert_ne!(older, current);
    started(other_hash);
    started(unknown);
    rig.finish().await;
}

#[tokio::test]
async fn after_the_ttl_a_committed_key_starts_a_new_session() {
    // Arrange
    let rig = Rig::new().await;
    let mut owner = rig.owner().await;
    let (_, committed) = file(&mut owner, rig.account, rig.root, "photo.jpg", &hash(1)).await;
    committed_session(&mut owner, rig.account, "k1", committed).await;
    close(owner).await;
    ticks_past_ttl(&rig.clock);

    // Act
    let session = started(
        rig.start(request(rig.root, "photo.jpg", 3 * MIB, "k1"))
            .await,
    );

    // Assert
    assert_eq!(session.need_blocks, vec![0, 1]);
    assert_eq!(rig.reserved().await, 3 * MIB);
    assert_eq!(rig.sessions().await, 1);
    assert_eq!(
        rig.count(&format!(
            "SELECT count(*) FROM upload_sessions WHERE account_id = '{}' AND committed_revision_id IS NULL",
            rig.account
        ))
        .await,
        1
    );
    rig.finish().await;
}

#[tokio::test]
async fn committed_rows_do_not_count_toward_the_session_cap() {
    // Arrange
    let rig = Rig::new().await;
    let mut owner = rig.owner().await;
    for index in 0..8 {
        let name = format!("done{index}");
        let (_, committed) = file(&mut owner, rig.account, rig.root, &name, &hash(1)).await;
        committed_session(&mut owner, rig.account, &format!("c{index}"), committed).await;
    }
    close(owner).await;

    // Act
    let outcome = rig.start(request(rig.root, "new.jpg", MIB, "k1")).await;

    // Assert
    started(outcome);
    assert_eq!(rig.sessions().await, 9);
    rig.finish().await;
}
