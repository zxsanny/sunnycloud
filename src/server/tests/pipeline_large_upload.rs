//! AZ-3655 (E-22/p03), flow F4 through the real `sunnycloud serve` binary on PostgreSQL 18 and a blob volume over
//! HTTP: a 64 MiB file over four HTTP/2 lanes (AC-1), resume after a dropped connection (AC-2) and typed
//! refusals (AC-3). The account guard and the commit effects (AC-4) are in `pipeline_large_upload_account.rs`, session
//! expiry, the scheduled orphan sweep and the SIGKILL cases (AC-5, AC-68) in `pipeline_large_upload_cleanup.rs`.
//!
//! AC-6 (every F4 operation has a production caller, both janitors are scheduled) is proven by behaviour, not by
//! the text of the calling files: start, block, state and commit run in AC-1 and AC-2, the quota reserve and its
//! release in AC-1 to AC-3, the abort in AC-6 here, the blob effect, the media effect and the feed stamp in AC-1
//! and in `pipeline_large_upload_account.rs`, and the two janitors in `pipeline_large_upload_cleanup.rs`.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::time::Instant;

use pipeline_support::large::{LANES, LargeFile, MIB, indexes};
use pipeline_support::{Pipeline, WITHIN, uuid_of};
use sc_ids::{BLOCK_SIZE, hash_block};
use serde_json::Value;
use uuid::Uuid;

/// One held poll per principal, so a probe answered 429 proves the poll is parked (`Pipeline::park`).
const ONE_HOLD: (&str, &str) = ("max_holds_per_principal", "1");
/// The long-poll's `wait`, longer than the commit takes.
const HOLD_SECONDS: u64 = 25;

#[tokio::test(flavor = "multi_thread")]
async fn ac1_a_64_mib_file_over_four_h2_lanes_commits_wakes_a_long_poll_and_downloads_with_the_same_hash()
 {
    // Arrange: the long-poll from the feed head is proven parked on the server before the commit is sent.
    let pipeline = Pipeline::start(&[ONE_HOLD]).await;
    let folder = pipeline.folder("ac1");
    let file = LargeFile::new("large.bin", 64 * MIB, 3);
    let seq_before = pipeline.feed_seq();
    let upload = pipeline.started(folder, &file);
    pipeline
        .put_blocks(upload, &file, &file.all_blocks(), LANES)
        .await;
    let poll = pipeline.park(&pipeline.device, &pipeline.feed_cursor(), HOLD_SECONDS);

    // Act
    let sent = Instant::now();
    let committed = pipeline.commit_upload(upload, folder, &file);
    let (polled, woke_at) = poll.join().expect("the long-poll thread ends");
    let seq_after = pipeline.feed_seq();

    // Assert
    assert_eq!(committed.status, 200, "{committed:?}");
    let committed = committed.json();
    assert_eq!(committed["outcome"], "published");
    let node = uuid_of(&committed, "node_id");
    assert_eq!(
        pipeline.node(node)["current_revision"],
        committed["revision_id"]
    );
    assert_eq!(seq_after, seq_before + 1);
    assert_eq!(pipeline.reserved_bytes().await, 0);
    assert_eq!(polled.status, 200, "{polled:?}");
    let woken: Vec<Uuid> = polled.json()["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| uuid_of(item, "node_id"))
        .collect();
    assert_eq!(woken, [node]);
    assert!(
        woke_at.duration_since(sent) < WITHIN,
        "the poll was not woken"
    );
    assert_eq!(
        hash_block(&pipeline.download(node)),
        hash_block(&file.bytes)
    );
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac2_after_a_dropped_connection_the_session_asks_only_for_the_missing_blocks() {
    // Arrange: 10 of 32 blocks acknowledged, block 10 cut off mid-body.
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("ac2");
    let file = LargeFile::new("resumed.bin", 32 * BLOCK_SIZE, 5);
    let upload = pipeline.started(folder, &file);
    for index in 0..10 {
        assert_eq!(pipeline.put_block(upload, &file, index).status, 204);
    }
    pipeline.drop_block_midway(upload, &file, 10);

    // Act
    let state = pipeline.upload_state(upload);
    let need = indexes(&state.json()["need_blocks"]);
    pipeline.put_blocks(upload, &file, &need, LANES).await;
    let committed = pipeline.commit_upload(upload, folder, &file);

    // Assert
    assert_eq!(need, (10..32).collect::<Vec<_>>());
    assert_eq!(committed.status, 200, "{committed:?}");
    let stored = pipeline.download(uuid_of(&committed.json(), "node_id"));
    assert!(
        stored
            .chunks(BLOCK_SIZE)
            .all(|block| block.iter().any(|byte| *byte != 0)),
        "a zero-filled block"
    );
    assert!(stored == file.bytes, "the stored file differs");
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac3_quota_bad_hash_early_commit_and_bad_name_reach_the_client_as_typed_refusals() {
    // Arrange: a 16 MiB quota, a 4-block session within it.
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("ac3");
    pipeline
        .arrange("UPDATE quota SET limit_bytes = 16777216 WHERE account_id = $1")
        .await;
    let too_big = LargeFile::new("too-big.bin", 64 * MIB, 6);
    let file = LargeFile::new("partial.bin", 4 * BLOCK_SIZE, 7);
    let upload = pipeline.started(folder, &file);
    let reserved_before = pipeline.reserved_bytes().await;
    let wrong = hash_block(b"some other block").to_string();
    assert_eq!(pipeline.put_block(upload, &file, 1).status, 204);

    // Act
    let over_quota = pipeline.start_upload(folder, &too_big, &too_big.name);
    let reserved_after = pipeline.reserved_bytes().await;
    let bad_hash = pipeline.put_block_hashed(upload, &file, 0, &wrong);
    let state = pipeline.upload_state(upload).json();
    let early = pipeline.commit_upload(upload, folder, &file);
    let bad_name = pipeline.start_upload(folder, &file, "bad/name");

    // Assert
    assert_eq!(
        (over_quota.status, over_quota.json()["code"].clone()),
        (507, "quota_exceeded".into())
    );
    assert_eq!(reserved_after, reserved_before);
    assert_eq!(bad_hash.status, 422, "{bad_hash:?}");
    assert_eq!(indexes(&state["need_blocks"]), [0, 2, 3]);
    assert_eq!(early.status, 409, "{early:?}");
    assert_eq!(indexes(&early.json()["need_blocks"]), [0, 2, 3]);
    assert!((400..500).contains(&bad_name.status), "{bad_name:?}");
    let listed: Vec<Value> = pipeline.children(folder);
    assert!(
        listed.iter().all(|node| node["name"] != "bad/name"),
        "{listed:?}"
    );
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac6_an_aborted_upload_leaves_no_session_no_blob_row_and_no_reservation() {
    // Arrange: one of four blocks acknowledged, so the session holds a blob and a reservation.
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("ac6");
    let baseline = pipeline.reserved_bytes().await;
    let file = LargeFile::new("aborted.bin", 4 * BLOCK_SIZE, 14);
    let upload = pipeline.started(folder, &file);
    assert_eq!(pipeline.put_block(upload, &file, 0).status, 204);
    let blob = pipeline.session_blob(upload).await.expect("the session");
    let reserved_while_open = pipeline.reserved_bytes().await;

    // Act
    let aborted = pipeline.abort_upload(upload);
    let state = pipeline.upload_state(upload);

    // Assert
    assert_eq!(aborted.status, 204, "{aborted:?}");
    assert_eq!(
        reserved_while_open,
        baseline + i64::try_from(file.bytes.len()).expect("small")
    );
    assert_eq!(pipeline.reserved_bytes().await, baseline);
    assert_eq!(pipeline.session_blob(upload).await, None);
    assert_eq!(pipeline.blob_state(blob).await, None);
    assert_eq!(state.json()["code"], "upload_session_gone", "{state:?}");
    pipeline.finish().await;
}
