//! Staging files an offer left behind (AZ-4564): `<id>.stage-<16 hex>` beside the blob file. One older than the
//! sweep age is reported in `report` mode and removed in `delete` mode, whatever the blob's row says; a younger one,
//! or one written to between the scan and its removal, belongs to a running offer and stays.

use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use contracts::async_trait;
use sc_clock::Timestamp;
use sunnycloud_blobstore::{OrphanHook, OrphanHookPoint, OrphanStats};
use uuid::Uuid;

use crate::orphan_sweeper::rows::START;
use crate::orphan_sweeper::support::{AGE, Scene, blob_id};

fn system_time(at: Timestamp) -> SystemTime {
    let micros = u64::try_from(at.as_unix_micros()).expect("a timestamp after the epoch");
    UNIX_EPOCH + Duration::from_micros(micros)
}

/// The staging path `stored::stage` writes for this blob and suffix.
fn stage_path(scene: &Scene, id: Uuid, suffix: &str) -> PathBuf {
    let mut name = scene.path(id).into_os_string();
    name.push(format!(".stage-{suffix}"));
    name.into()
}

fn put_aged(path: &PathBuf, at: SystemTime) {
    fs::create_dir_all(path.parent().expect("folder")).expect("folders");
    fs::write(path, b"partial").expect("staging file");
    OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open the staging file")
        .set_modified(at)
        .expect("set the modification time");
}

fn put_stage(scene: &Scene, id: Uuid, suffix: &str, ago: Duration) -> PathBuf {
    let path = stage_path(scene, id, suffix);
    put_aged(&path, system_time(START) - ago);
    path
}

fn stats(found: u64, removed: u64, stale_stages: u64) -> OrphanStats {
    OrphanStats {
        found,
        removed,
        stale_stages,
    }
}

#[tokio::test]
async fn an_old_staging_file_is_removed_in_delete_mode_and_only_reported_in_report_mode() {
    // Arrange
    let scene = Scene::new().await;
    let old = put_stage(&scene, blob_id(3, 1), "00000000000000a1", 10 * AGE);
    let young = put_stage(&scene, blob_id(3, 2), "00000000000000a2", AGE / 5);
    let off = scene.sweeper("off", AGE);
    let report = scene.sweeper("report", AGE);
    let delete = scene.sweeper("delete", AGE);

    // Act
    let off_stats = Scene::run(&off, START).await;
    let after_off = old.exists();
    let reported = Scene::run(&report, START).await;
    let after_report = old.exists();
    let deleted = Scene::run(&delete, START).await;

    // Assert
    assert_eq!(off_stats, OrphanStats::default(), "off mode does nothing");
    assert!(after_off, "off mode keeps the staging file");
    assert_eq!(reported, stats(0, 0, 1));
    assert!(after_report, "report mode keeps the staging file");
    assert_eq!(deleted, stats(0, 1, 1));
    assert!(!old.exists(), "the old staging file is removed");
    assert!(young.exists(), "the young staging file stays");
    drop((off, report, delete));
    scene.finish().await;
}

#[tokio::test]
async fn an_old_staging_file_beside_a_blob_with_a_row_is_removed_and_the_blob_stays() {
    // Arrange
    let scene = Scene::new().await;
    let id = blob_id(4, 1);
    scene.insert_rows(&[id], "committed").await;
    scene.file_aged(id, START, 10 * AGE);
    let stage = put_stage(&scene, id, "1234567890abcdef", 10 * AGE);
    let sweeper = scene.sweeper("delete", AGE);

    // Act
    let deleted = Scene::run(&sweeper, START).await;

    // Assert
    assert_eq!(deleted, stats(0, 1, 1));
    assert!(!stage.exists());
    assert!(scene.has_file(id), "the blob file is not touched");
    drop(sweeper);
    scene.finish().await;
}

#[tokio::test]
async fn names_that_only_look_like_staging_files_are_left_alone() {
    // Arrange
    let scene = Scene::new().await;
    let id = blob_id(5, 1);
    let kept = [
        stage_path(&scene, id, "00000000000000A1"),
        stage_path(&scene, id, "00000000000000a"),
        stage_path(&scene, id, "00000000000000a100"),
        stage_path(&scene, id, "00000000000000a1.gc"),
    ];
    for path in &kept {
        put_aged(path, system_time(START) - 10 * AGE);
    }
    let sweeper = scene.sweeper("delete", AGE);

    // Act
    let deleted = Scene::run(&sweeper, START).await;

    // Assert
    assert_eq!(deleted, OrphanStats::default());
    for path in &kept {
        assert!(path.exists(), "{} was removed", path.display());
    }
    drop(sweeper);
    scene.finish().await;
}

/// Writes to the staging file between the scan and its re-check, as a running offer would.
struct Writes(PathBuf);

#[async_trait]
impl OrphanHook for Writes {
    async fn at(&self, point: OrphanHookPoint) {
        if let OrphanHookPoint::BeforeStageRecheck(_) = point {
            put_aged(&self.0, system_time(START));
        }
    }
}

#[tokio::test]
async fn a_staging_file_written_to_after_the_scan_is_kept() {
    // Arrange
    let scene = Scene::new().await;
    let stage = put_stage(&scene, blob_id(6, 1), "00000000000000b1", 10 * AGE);
    let sweeper = scene.hooked("delete", Arc::new(Writes(stage.clone())));

    // Act
    let deleted = Scene::run(&sweeper, START).await;

    // Assert
    assert_eq!(deleted, stats(0, 0, 1));
    assert!(stage.exists(), "the offer's staging file stays");
    drop(sweeper);
    scene.finish().await;
}

/// A data server's volume (AZ-4521): its held copies have no row, and only the stale staging file goes.
#[tokio::test]
async fn a_stages_only_sweep_removes_an_old_staging_file_and_keeps_an_old_rowless_blob() {
    // Arrange
    let scene = Scene::new().await;
    let held = blob_id(5, 1);
    scene.file_aged(held, START, 10 * AGE);
    let stage = put_stage(&scene, blob_id(5, 2), "00000000000000b1", 10 * AGE);
    let sweeper = scene.sweeper("delete", AGE).stages_only();

    // Act
    let swept = Scene::run(&sweeper, START).await;

    // Assert
    assert_eq!(swept, stats(0, 1, 1));
    assert!(!stage.exists(), "the old staging file is removed");
    assert!(scene.has_file(held), "the rowless blob file stays");
    drop(sweeper);
    scene.finish().await;
}
