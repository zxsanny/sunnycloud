//! AZ-3655 (E-22/p03), flow F4 through the real `sunnycloud serve` binary on PostgreSQL 18 and a blob volume over
//! HTTP: a 64 MiB file over four HTTP/2 lanes (AC-1). Resume after a dropped connection (AC-2), typed refusals
//! (AC-3), the abort (AC-6), the account guard and commit effects (AC-4), session expiry and the scheduled orphan
//! sweep (AC-5, AC-6) are proved by the component tests `resume.rs`, `start_refusals.rs`, `put_verify.rs`,
//! `commit_upload.rs`, `abort.rs`, `real_guard.rs`, `stamp_order.rs`, `real_plan.rs` and `reaper.rs` in `03_transfer`.
//! The SIGKILL during the commit (AC-68) stays in `pipeline_large_upload_cleanup.rs`.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::time::Instant;

use pipeline_support::large::{LANES, LargeFile, MIB};
use pipeline_support::{Pipeline, WITHIN, uuid_of};
use sc_ids::hash_block;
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
