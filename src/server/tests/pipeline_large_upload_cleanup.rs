//! AZ-3655 (E-22/p03), flow F4 through the real `sunnycloud serve` binary: session expiry from the scheduler (AC-5),
//! the scheduled orphan sweep (AC-6, the registration of `OrphanSweeper`) and a SIGKILL before and during the commit
//! (AC-68).
//!
//! Durations are set short through config (`_docs/02_document/tests/environment.md`; the test clock is only for
//! ACs that assert a production default): `upload_session_ttl` and `orphan_sweep_age` at their minimum (1 min),
//! the reaper and the orphan sweep every few seconds, and the tests poll until the outcome shows.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::fs;
use std::time::{Duration, Instant, SystemTime};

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

#[tokio::test(flavor = "multi_thread")]
async fn ac5_the_scheduled_reaper_removes_an_idle_session_and_releases_its_reservation() {
    // Arrange
    let pipeline = Pipeline::start(&SHORT_SESSIONS).await;
    let folder = pipeline.folder("ac5");
    let baseline = pipeline.reserved_bytes().await;
    let file = LargeFile::new("idle.bin", 4 * BLOCK_SIZE, 11);
    let upload = pipeline.started(folder, &file);
    assert_eq!(pipeline.put_block(upload, &file, 0).status, 204);
    let blob = pipeline.session_blob(upload).await.expect("the session");
    let reserved_while_open = pipeline.reserved_bytes().await;

    // Act
    pipeline
        .wait_session_gone(upload, Instant::now() + EXPIRY_BOUND)
        .await;

    // Assert
    assert_eq!(
        reserved_while_open,
        baseline + i64::try_from(file.bytes.len()).expect("small")
    );
    assert_eq!(pipeline.reserved_bytes().await, baseline);
    assert_eq!(pipeline.blob_state(blob).await, None);
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac6_the_scheduled_orphan_sweep_removes_an_old_stray_blob_file_and_keeps_a_young_one() {
    // Arrange: two blob files with no row; the old one is modified 5 min ago, past `orphan_sweep_age` (1 min).
    let pipeline =
        Pipeline::start(&[("orphan_sweep_age", "1m"), ("orphan_sweep_interval", "2s")]).await;
    let (old, young) = (Uuid::new_v4(), Uuid::new_v4());
    for blob in [old, young] {
        let path = pipeline.blob_file(blob);
        fs::create_dir_all(path.parent().expect("a blob folder")).expect("the blob folder");
        fs::write(&path, b"a file no row names").expect("a stray file");
    }
    let five_minutes = Duration::from_secs(300);
    fs::File::options()
        .write(true)
        .open(pipeline.blob_file(old))
        .expect("the old file")
        .set_modified(SystemTime::now() - five_minutes)
        .expect("backdate the file");

    // Act
    pipeline
        .wait_file_gone(old, Instant::now() + EXPIRY_BOUND)
        .await;

    // Assert
    assert!(
        pipeline.blob_file(young).is_file(),
        "a young file was swept"
    );
    assert!(
        pipeline
            .server
            .lines()
            .iter()
            .any(|line| line.contains("orphan blob file")),
        "the sweep logged no orphan"
    );
    pipeline.finish().await;
}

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
async fn ac68_sigkill_before_the_commit_leaves_no_dangling_revision_and_the_upload_is_cleaned_up() {
    // Arrange
    let (mut pipeline, _, _, upload, blob) = acknowledged_upload("ac68-before").await;
    assert!(pipeline.blob_file(blob).is_file());

    // Act
    pipeline.crash_and_restart();

    // Assert
    assert_uncommitted_upload_cleaned(&pipeline, upload, blob).await;
    pipeline.finish().await;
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
