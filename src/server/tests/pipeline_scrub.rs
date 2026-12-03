//! AZ-3667 (E-22/p14), flow F15 through the real `sunnycloud` binary on PostgreSQL 18 and a blob volume, over HTTP
//! with real uploads: clean runs of the scheduled cycle and `scrub run --full` (AC-1), and a flipped byte and a removed
//! file reported as findings, audit events, health and a clean download failure (AC-2). The scheduled metrics, one
//! `scrub_summary` per run (AC-3), the pause while the activity gauge is above `scrub_pause_active_streams` (AC-4) and
//! the full scrub beside uploads and the GC (AC-80) are proved by `termination.rs`, `cycle.rs`, `pause.rs` and
//! `races.rs` in `04_blobstore`.
//!
//! Corruption is seeded on the volume from outside. Durations are short config (`scrub_interval`) and every wait
//! polls. `scrub run` is a separate process with no listener, so the CLI's outcome is its exit code, its counts, the
//! audit log and the blob rows.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::time::{Duration, Instant};

use pipeline_support::Pipeline;
use pipeline_support::scrub::Stored;
use uuid::Uuid;

const BOUND: Duration = Duration::from_secs(60);
const SCHEDULER_TASK: &str = "scrub_janitor";

fn deadline() -> Instant {
    Instant::now() + BOUND
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

/// Three small files, a photo with its two derived blobs and a two-block file; the committed blob count is 7.
async fn volume(pipeline: &Pipeline) -> (Vec<Stored>, [Uuid; 2]) {
    let docs = pipeline.folder("docs");
    let mut files = Vec::new();
    for (index, size) in [3000, 70_000, 1_500_000].into_iter().enumerate() {
        let seed = 10 + index as u64;
        files.push(
            pipeline
                .small(docs, &format!("f{index}.bin"), size, seed)
                .await,
        );
    }
    let (photo, derived) = pipeline.photo_with_derived(docs, "cat.jpg", 5).await;
    files.push(photo);
    files.push(pipeline.large(docs, "big.bin", 2, 6).await);
    (files, derived)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac1_the_scheduled_cycle_and_a_full_cli_run_find_nothing_and_status_shows_a_clean_volume() {
    // Arrange
    let pipeline = Pipeline::start(&[("scrub_interval", "6s")]).await;
    volume(&pipeline).await;
    pipeline.make_admin().await;
    let blobs = pipeline.committed_blobs().await;

    // Act
    pipeline
        .poll(
            "the scheduled cycle did not scrub every blob",
            deadline(),
            async || {
                pipeline.janitor_cycles(SCHEDULER_TASK) >= 1 && pipeline.never_scrubbed().await == 0
            },
        )
        .await;
    let scheduled = pipeline.summaries().await;
    let full = pipeline.scrub_run(true);
    let status = pipeline.scrub_status();

    // Assert
    assert_eq!(blobs.len(), 7);
    let scheduled_checked: u64 = scheduled
        .iter()
        .map(|s| s["checked"].as_u64().unwrap_or(0))
        .sum();
    assert!(scheduled_checked >= 7, "{scheduled:?}");
    assert!(
        scheduled
            .iter()
            .all(|s| s["mismatched"] == 0 && s["missing"] == 0),
        "{scheduled:?}"
    );
    assert_eq!(full.code, Some(0), "{full:?}");
    assert_eq!(
        (
            full.count("checked"),
            full.count("mismatched"),
            full.count("missing")
        ),
        (7, 0, 0)
    );
    assert!(status["oldest_scrubbed_at_micros"].is_i64(), "{status}");
    assert_eq!(
        (&status["unscrubbed"], &status["unavailable"]),
        (&0.into(), &0.into())
    );
    assert!(pipeline.findings().await.is_empty());
    assert!(pipeline.unavailable_blobs().await.is_empty());
    assert_eq!(pipeline.blobstore_health().0, "ok");
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac2_a_flipped_byte_and_a_removed_file_exit_2_with_two_findings_degraded_health_and_a_clean_download_failure()
 {
    // Arrange: one corrupt original, one missing derived blob.
    let pipeline = Pipeline::start(&[]).await;
    let (files, derived) = volume(&pipeline).await;
    pipeline.make_admin().await;
    let (corrupt, missing) = (&files[0], derived[0]);
    pipeline.corrupt(corrupt.blob);
    pipeline.remove_file(missing);

    // Act
    let run = pipeline.scrub_run(true);
    let download = pipeline.call(
        "GET",
        &format!("/api/v1/nodes/{}/content", corrupt.node),
        &[],
        &[],
    );
    let healthy = pipeline.download(files[1].node);
    let (health, detail) = pipeline.blobstore_health();
    let status = pipeline.scrub_status();

    // Assert
    assert_eq!(run.code, Some(2), "{run:?}");
    assert_eq!(
        (run.count("mismatched"), run.count("missing")),
        (1, 1),
        "{run:?}"
    );
    let mut want = vec![
        (corrupt.blob, "corrupt/scrub".to_owned()),
        (missing, "missing/scrub".to_owned()),
    ];
    want.sort();
    assert_eq!(
        pipeline.finding_pairs().await,
        want,
        "no extra event after the failed download"
    );
    assert_eq!(
        pipeline.unavailable_blobs().await,
        sorted(vec![corrupt.blob, missing])
    );
    assert_eq!(
        (health.as_str(), detail.as_str()),
        ("degraded", "2 blobs unavailable")
    );
    assert_eq!(status["unavailable"], 2);
    assert_eq!(download.status, 404, "{download:?}");
    assert_eq!(download.code(), "content_unavailable");
    let head = &corrupt.bytes[..64];
    assert!(
        !download.body.windows(64).any(|w| w == head),
        "plaintext served"
    );
    assert_eq!(healthy, files[1].bytes);
    let summaries = pipeline.summaries().await;
    assert_eq!(summaries.len(), 1);
    assert_eq!(
        (&summaries[0]["mismatched"], &summaries[0]["missing"]),
        (&1.into(), &1.into())
    );
    pipeline.finish().await;
}
