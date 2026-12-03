//! AZ-3655 (E-22/p03), flow F4 through the real `sunnycloud serve` binary: a SIGKILL during the commit (AC-68). The
//! scheduled session expiry (AC-5), the scheduled orphan sweep (AC-6) and the SIGKILL before the commit are proved by
//! the component tests `reaper.rs`, `age.rs` and `crash_cases.rs` and by `composition_scheduling.rs`.
//!
//! Durations are set short through config (`_docs/02_document/tests/environment.md`; the test clock is only for
//! ACs that assert a production default): `upload_session_ttl` and `orphan_sweep_age` at their minimum (1 min),
//! the reaper and the orphan sweep every few seconds, and the tests poll until the outcome shows.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::time::{Duration, Instant};

use pipeline_support::large::{LANES, LargeFile};
use pipeline_support::{Pipeline, uuid_of};
use sc_ids::BLOCK_SIZE;
use uuid::Uuid;

/// `upload_session_ttl` at its minimum, the session reaper every second.
const SHORT_SESSIONS: [(&str, &str); 2] = [
    ("upload_session_ttl", "1m"),
    ("session_reap_interval", "1s"),
];
/// Long enough for a session to expire (1 min after its last checkpoint) and the reaper to run.
const EXPIRY_BOUND: Duration = Duration::from_secs(150);

/// The settings of AC-68: short sessions plus the orphan sweep at its minimum age, every 2 s.
const CRASH_SETTINGS: [(&str, &str); 4] = [
    SHORT_SESSIONS[0],
    SHORT_SESSIONS[1],
    ("orphan_sweep_age", "1m"),
    ("orphan_sweep_interval", "2s"),
];

/// After the restart: the expired session is reaped, its file swept and its reservation released, and no revision
/// references a missing blob.
async fn assert_uncommitted_upload_cleaned(pipeline: &Pipeline, upload: Uuid, blob: Uuid) {
    pipeline
        .wait_session_gone(upload, Instant::now() + EXPIRY_BOUND)
        .await;
    pipeline
        .wait_file_gone(blob, Instant::now() + EXPIRY_BOUND)
        .await;
    let swept = pipeline
        .server
        .lines()
        .iter()
        .any(|line| line.contains("orphan blob file"));
    eprintln!(
        "AC-68: the blob file was removed by the {}",
        if swept {
            "orphan sweep"
        } else {
            "session reaper"
        }
    );
    assert_eq!(pipeline.blob_state(blob).await, None);
    assert_eq!(pipeline.reserved_bytes().await, 0);
    assert_eq!(pipeline.revision_count().await, 0);
    assert_eq!(pipeline.dangling_revisions().await, Vec::<String>::new());
}

/// A pipeline with an upload of 4 acknowledged blocks; returns its folder, file, session and blob.
async fn acknowledged_upload(name: &str) -> (Pipeline, Uuid, LargeFile, Uuid, Uuid) {
    let pipeline = Pipeline::start(&CRASH_SETTINGS).await;
    let folder = pipeline.folder(name);
    let file = LargeFile::new("crashed.bin", 4 * BLOCK_SIZE, 12);
    let upload = pipeline.started(folder, &file);
    pipeline
        .put_blocks(upload, &file, &file.all_blocks(), LANES)
        .await;
    let blob = pipeline.session_blob(upload).await.expect("the session");
    (pipeline, folder, file, upload, blob)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac68_sigkill_during_the_commit_leaves_either_a_whole_revision_or_a_cleaned_up_upload() {
    // Arrange
    let (mut pipeline, folder, file, upload, blob) = acknowledged_upload("ac68-during").await;
    let body = Pipeline::commit_body(upload, folder, &file);

    // Act: the commit request is written, the process killed before its answer is read.
    let in_flight = pipeline.send_unanswered("POST", "/api/v1/commits", &body);
    pipeline.crash_and_restart();
    drop(in_flight);

    // Assert
    if pipeline.revision_count().await == 0 {
        eprintln!("AC-68 during commit: the commit did not survive the kill");
        assert_uncommitted_upload_cleaned(&pipeline, upload, blob).await;
    } else {
        eprintln!("AC-68 during commit: the commit survived the kill");
        assert_eq!(pipeline.dangling_revisions().await, Vec::<String>::new());
        assert_eq!(pipeline.reserved_bytes().await, 0);
        let listed = pipeline.children(folder);
        let node = uuid_of(&listed[0], "node_id");
        assert!(
            pipeline.download(node) == file.bytes,
            "the stored file differs"
        );
    }
    pipeline.finish().await;
}
