//! AC-3: the health probe and the blobstore `HealthContributor`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use contracts::{BlobError, HealthContributor, HealthStatus};
use rustix::fs::statvfs;
use sunnycloud_blobstore::{BlobHealth, BlobHealthContributor};

use crate::maintenance::support::Rig;

const MIB: u64 = 1 << 20;
/// Free space other tests may add or take on the shared filesystem while the probes run (a CI run measured 3.3 MB).
const SHARED_FILESYSTEM_DRIFT: u64 = 16 * MIB;

fn health(rig: &Rig, reserve: u64) -> Arc<BlobHealth> {
    let mut config = rig.config.clone();
    config.blob_free_reserve = reserve;
    Arc::new(BlobHealth::new(&config, rig.api.clone()).expect("health"))
}

fn filesystem_free(rig: &Rig) -> u64 {
    let stat = statvfs(&rig.volume).expect("statvfs");
    stat.f_bavail * stat.f_frsize
}

/// AC-3, one rig and one probe after the other: the unavailable count is the number of rows with the mark and the
/// contributor is degraded; a read-only root is not writable and a writable one is; free bytes follow the
/// filesystem and the floor decides `below_floor`; a volume that is not there fails the probe and takes the
/// contributor down.
#[tokio::test(flavor = "multi_thread")]
async fn the_probe_and_the_contributor_report_unavailable_rows_writability_free_space_and_a_missing_volume()
 {
    // Arrange
    let rig = Rig::new().await;
    let mut ids = Vec::new();
    for seed in 0..8 {
        ids.push(rig.store(1024, seed).await.blob_id);
    }
    let probe = health(&rig, 0);
    let contributor = BlobHealthContributor::new(Arc::clone(&probe));
    let free = filesystem_free(&rig);
    let under_floor = health(&rig, free + 64 * MIB);
    let above_floor = health(&rig, 1);
    let no_floor = health(&rig, 0);
    let mut missing_config = rig.config.clone();
    missing_config.blob_root = Some(
        rig.volume
            .join("not-mounted")
            .to_string_lossy()
            .into_owned(),
    );
    let missing_probe =
        Arc::new(BlobHealth::new(&missing_config, rig.api.clone()).expect("health"));
    let missing_contributor = BlobHealthContributor::new(Arc::clone(&missing_probe));

    // Act
    let clean = (
        probe.probe().await.expect("probe"),
        contributor.check().await,
    );
    for id in &ids[..5] {
        rig.db
            .admin_exec(&format!(
                "UPDATE blobs SET unavailable_at = 'epoch'::timestamptz WHERE id = '{id}'"
            ))
            .await;
    }
    let marked = probe.probe().await.expect("probe");
    let item = contributor.check().await;
    let writable = probe.probe().await.expect("probe");
    fs::set_permissions(&rig.volume, fs::Permissions::from_mode(0o555)).expect("read-only root");
    let read_only = probe.probe().await;
    fs::set_permissions(&rig.volume, fs::Permissions::from_mode(0o755)).expect("restore");
    let under = under_floor.probe().await.expect("probe");
    let above = above_floor.probe().await.expect("probe");
    let none = no_floor.probe().await.expect("probe");
    let after = filesystem_free(&rig);
    let missing = missing_probe.probe().await;
    let missing_item = missing_contributor.check().await;

    // Assert
    assert_eq!(clean.0.unavailable_count, 0, "unavailable count");
    assert_eq!(clean.1.status, HealthStatus::Ok, "unavailable count");
    assert_eq!(marked.unavailable_count, 5, "unavailable count");
    assert_eq!(item.status, HealthStatus::Degraded, "unavailable count");
    assert!(!item.detail.is_empty(), "unavailable count");
    assert_eq!(contributor.name(), "blobstore", "unavailable count");
    assert!(writable.writable, "read-only root");
    assert!(
        !read_only.expect("probe of a read-only root").writable,
        "read-only root"
    );
    assert!(under.below_floor, "free bytes and the floor");
    assert!(!above.below_floor, "free bytes and the floor");
    assert!(!none.below_floor, "free bytes and the floor");
    // Other tests of the run write on the same filesystem, so the reading lies between the two statvfs readings
    // around the probes, give or take SHARED_FILESYSTEM_DRIFT, not within a fixed distance of each.
    let (lowest, highest) = (free.min(after), free.max(after));
    for state in [under, above, none] {
        assert!(
            state.free_bytes + SHARED_FILESYSTEM_DRIFT >= lowest
                && state.free_bytes <= highest + SHARED_FILESYSTEM_DRIFT,
            "free bytes and the floor: {} outside {lowest}..{highest}",
            state.free_bytes
        );
    }
    assert!(
        matches!(missing, Err(BlobError::Io(_))),
        "a missing volume: {missing:?}"
    );
    assert_eq!(missing_item.status, HealthStatus::Down, "a missing volume");
    drop((
        probe,
        contributor,
        under_floor,
        above_floor,
        no_floor,
        missing_probe,
        missing_contributor,
    ));
    rig.finish().await;
}
