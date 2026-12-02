//! AZ-3655 (E-22/p03), flow F4, AC-4 through the real `sunnycloud serve` binary: the account guard and the commit
//! effects. A request of an account in `deleting` is refused as `account_not_active` by the guard each upload
//! operation reaches (`UploadPorts::guard` at the start, the tree commit's guard at the commit), and a JPEG commit
//! runs the blob and media effects inside its transaction before the feed stamp.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::time::{Duration, Instant};

use pipeline_support::Pipeline;
use pipeline_support::large::LargeFile;
use pipeline_support::uuid_of;
use sc_ids::BLOCK_SIZE;

const MIB: usize = 1024 * 1024;
const LANES: usize = 4;
/// `session_cache_ttl` at its maximum: how long an authenticated principal is served from the cache.
const SESSION_CACHE_TTL: Duration = Duration::from_secs(3);

fn all_blocks(file: &LargeFile) -> Vec<usize> {
    (0..file.blocks()).collect()
}

const DELETING: &str = "UPDATE accounts SET state = 'deleting' WHERE id = $1";

#[tokio::test(flavor = "multi_thread")]
async fn ac4_a_commit_of_a_deleting_account_is_refused_as_account_not_active() {
    // Arrange: the device's principal stays cached for `session_cache_ttl` (its 3 s maximum), so a commit sent
    // within it passes authentication and meets the guard inside the commit transaction. The cache entry is stored
    // on a miss and not renewed on a hit, so its age at the commit is not observable: a commit that missed it is
    // refused 401 at authentication. Then (once) the account is made active again, one authenticated call refills
    // the entry (a refused miss stores nothing, so that call is the fill) and the deleting commit is sent again.
    let pipeline = Pipeline::start(&[("session_cache_ttl", "3s")]).await;
    let folder = pipeline.folder("ac4");
    let file = LargeFile::jpeg("photo.jpg", 3 * MIB, 8);
    let upload = pipeline.started(folder, &file);
    pipeline
        .put_blocks(upload, &file, &all_blocks(&file), LANES)
        .await;
    let mut filled = Instant::now();
    let blob = pipeline.session_blob(upload).await.expect("the session");
    pipeline.arrange(DELETING).await;

    // Act
    let mut sent = Instant::now();
    let mut refused = pipeline.commit_upload(upload, folder, &file);
    if refused.status == 401 {
        eprintln!("AC-4: the commit missed the session cache (401); refilled and sent again");
        pipeline
            .arrange("UPDATE accounts SET state = 'active' WHERE id = $1")
            .await;
        filled = Instant::now();
        let refill = pipeline.upload_state(upload);
        assert_eq!(refill.status, 200, "{refill:?}");
        pipeline.arrange(DELETING).await;
        sent = Instant::now();
        refused = pipeline.commit_upload(upload, folder, &file);
    }

    // Assert
    let age = sent.duration_since(filled);
    assert!(
        age < SESSION_CACHE_TTL,
        "the commit was sent {age:?} after the cache fill, past session_cache_ttl {SESSION_CACHE_TTL:?}"
    );
    assert_eq!(refused.json()["code"], "account_not_active", "{refused:?}");
    assert_eq!(pipeline.revision_count().await, 0);
    assert_eq!(pipeline.job_count().await, 0);
    assert_eq!(
        pipeline.blob_state(blob).await.as_deref(),
        Some("uploading")
    );
    pipeline.finish().await;
}

/// A start sent after the account became `deleting`, while its principal is still cached (see the commit case above):
/// the upload guard of the transfer component refuses it before any quota is reserved. A start has no session of its
/// own to refill the cache, so a listing refills it on a 401.
#[tokio::test(flavor = "multi_thread")]
async fn ac4_a_start_for_a_deleting_account_is_refused_as_account_not_active_without_reserving_quota()
 {
    // Arrange: the folder call fills the principal cache; the account is made deleting right after it.
    let pipeline = Pipeline::start(&[("session_cache_ttl", "3s")]).await;
    let mut filled = Instant::now();
    let folder = pipeline.folder("ac4-start");
    let file = LargeFile::new("late.bin", 2 * BLOCK_SIZE, 13);
    let reserved_before = pipeline.reserved_bytes().await;
    pipeline.arrange(DELETING).await;

    // Act
    let mut sent = Instant::now();
    let mut refused = pipeline.start_upload(folder, &file, &file.name);
    if refused.status == 401 {
        eprintln!("AC-4: the start missed the session cache (401); refilled and sent again");
        pipeline
            .arrange("UPDATE accounts SET state = 'active' WHERE id = $1")
            .await;
        filled = Instant::now();
        let listed = pipeline.children(folder);
        assert!(listed.is_empty(), "{listed:?}");
        pipeline.arrange(DELETING).await;
        sent = Instant::now();
        refused = pipeline.start_upload(folder, &file, &file.name);
    }

    // Assert
    let age = sent.duration_since(filled);
    assert!(
        age < SESSION_CACHE_TTL,
        "the start was sent {age:?} after the cache fill, past session_cache_ttl {SESSION_CACHE_TTL:?}"
    );
    assert_eq!(refused.json()["code"], "account_not_active", "{refused:?}");
    assert_eq!(pipeline.reserved_bytes().await, reserved_before);
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac4_a_jpeg_commit_runs_the_blob_and_media_effects_in_its_transaction_before_the_feed_stamp()
 {
    // Arrange: one JPEG committed; a second one prepared, then the account's feed row removed so the stamp, last
    // in the transaction, fails.
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("ac4");
    let first = LargeFile::jpeg("first.jpg", 3 * MIB, 9);
    let second = LargeFile::jpeg("second.jpg", 3 * MIB, 10);
    let first_upload = pipeline.started(folder, &first);
    let second_upload = pipeline.started(folder, &second);
    for (upload, file) in [(first_upload, &first), (second_upload, &second)] {
        pipeline
            .put_blocks(upload, file, &all_blocks(file), LANES)
            .await;
    }
    let first_blob = pipeline
        .session_blob(first_upload)
        .await
        .expect("a session");
    let second_blob = pipeline
        .session_blob(second_upload)
        .await
        .expect("a session");

    // Act
    let committed = pipeline.commit_upload(first_upload, folder, &first);
    let jobs_after_commit = pipeline.job_count().await;
    pipeline
        .arrange("DELETE FROM account_feeds WHERE account_id = $1")
        .await;
    let rolled_back = pipeline.commit_upload(second_upload, folder, &second);

    // Assert
    assert_eq!(committed.status, 200, "{committed:?}");
    let revision = uuid_of(&committed.json(), "revision_id");
    assert_eq!(pipeline.job_kinds(revision).await, ["stills"]);
    assert_eq!(jobs_after_commit, 1);
    assert_eq!(
        pipeline.blob_state(first_blob).await.as_deref(),
        Some("committed")
    );
    assert_eq!(rolled_back.status, 500, "{rolled_back:?}");
    assert_eq!(pipeline.job_count().await, 1);
    assert_eq!(pipeline.revision_count().await, 1);
    assert_eq!(
        pipeline.blob_state(second_blob).await.as_deref(),
        Some("uploading")
    );
    assert!(pipeline.session_blob(second_upload).await.is_some());
    pipeline.finish().await;
}
