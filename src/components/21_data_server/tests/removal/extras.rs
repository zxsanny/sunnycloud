//! AC-9: a delay below the floor is refused, and the defaults are D12's. The copy engine writes a copy's owners line
//! before it offers the copy to 04. The folders of earlier enrolments are cleared, the current one kept.

use std::fs;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::{
    BlobError, BlobRef, ByteRange, ByteStream, OfferOutcome, StoredBlobs, StoredCheck, VolumeUsage,
    async_trait,
};
use sunnycloud_blobstore::FileStoredBlobs;
use sunnycloud_data_server::{
    CopyEngine, CopyPorts, DELAY_FLOOR, RemovalKeeper, RemovalPorts, RemovalSettings,
    RemovalSettingsError, clear_old_enrolments,
};
use uuid::Uuid;

use crate::removal::copy_support::{Env, settings};
use crate::removal::support::{DAY, Holds, Server, files};

#[tokio::test(flavor = "multi_thread")]
async fn a_delay_of_six_days_is_refused_naming_the_floor() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let ports = RemovalPorts {
        stored: server.ds.stored.clone(),
        replica: env.api.clone(),
        lag: Holds::new(),
        main_clock: Holds::new(),
        clock: env.clock.clone(),
    };
    let short = RemovalSettings {
        delay: 6 * DAY,
        ..RemovalSettings::default()
    };

    // Act
    let refused = RemovalKeeper::new(server.ds.id, &server.ds.book, ports, short);

    // Assert
    let Err(error) = refused else {
        panic!("a six-day delay was accepted");
    };
    assert_eq!(
        error,
        RemovalSettingsError::DelayBelowFloor { floor: 7 * DAY }
    );
    assert!(error.to_string().contains("7 days"), "{error}");
    drop(server);
    env.finish().await;
}

#[test]
fn the_defaults_are_thirty_days_two_hundred_files_a_day_and_an_hour_of_clock_difference() {
    // Arrange
    let defaults = RemovalSettings::default();

    // Act
    let checked = defaults.checked();

    // Assert
    assert_eq!(checked, Ok(defaults));
    assert_eq!(defaults.delay, 30 * DAY);
    assert_eq!(DELAY_FLOOR, 7 * DAY);
    assert_eq!((defaults.threshold, defaults.window), (200, DAY));
    assert_eq!(defaults.clock_limit, Duration::from_secs(3600));
}

/// 04's port that notes, at each offer, whether the copy's owners line was already on disk.
struct Watching {
    inner: Arc<FileStoredBlobs>,
    owners_file: std::path::PathBuf,
    seen: Mutex<Vec<(Uuid, bool)>>,
}

#[async_trait]
impl StoredBlobs for Watching {
    async fn stored_len(&self, blob_id: Uuid) -> Result<u64, BlobError> {
        self.inner.stored_len(blob_id).await
    }

    async fn open_stored(
        &self,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, BlobError> {
        self.inner.open_stored(blob_id, range).await
    }

    async fn check_held(&self, blob: &BlobRef) -> Result<StoredCheck, BlobError> {
        self.inner.check_held(blob).await
    }

    async fn offer(
        &self,
        blob: &BlobRef,
        stored_len: u64,
        body: ByteStream,
    ) -> Result<OfferOutcome, BlobError> {
        let lines = fs::read_to_string(&self.owners_file).unwrap_or_default();
        let listed = lines
            .lines()
            .any(|line| line == format!("{} u", blob.blob_id));
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((blob.blob_id, listed));
        self.inner.offer(blob, stored_len, body).await
    }

    async fn volume_usage(&self) -> Result<VolumeUsage, BlobError> {
        self.inner.volume_usage().await
    }

    async fn held_ids(&self, after: Option<Uuid>, limit: u32) -> Result<Vec<Uuid>, BlobError> {
        self.inner.held_ids(after, limit).await
    }

    async fn remove_held(&self, blob_id: Uuid) -> Result<(), BlobError> {
        self.inner.remove_held(blob_id).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owners_line_is_on_disk_before_the_copy_is_offered() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let ids = files(&env, env.account, 0xb00, 2).await;
    let watching = Arc::new(Watching {
        inner: server.ds.stored.clone(),
        owners_file: server.owners_file(env.account),
        seen: Mutex::new(Vec::new()),
    });
    let ports = CopyPorts {
        link: server.ds.link.clone(),
        stored: watching.clone(),
        replica: env.api.clone(),
        space: server.ds.gauge.clone(),
        clock: env.clock.clone(),
    };
    let engine = CopyEngine::new(
        server.ds.id,
        &server.ds.staging,
        &server.ds.book,
        ports,
        settings(),
    );

    // Act
    let summary = engine.copy_step(100).await.expect("copy step");

    // Assert
    assert_eq!(summary.verified, 2);
    let mut seen = watching
        .seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    seen.sort();
    let mut expected: Vec<(Uuid, bool)> = ids.iter().map(|id| (*id, true)).collect();
    expected.sort();
    assert_eq!(seen, expected);
    drop((engine, watching, server));
    env.finish().await;
}

#[test]
fn the_folders_of_earlier_enrolments_are_cleared_and_the_current_one_stays() {
    // Arrange
    let scratch = std::env::temp_dir().join(format!("sc-enrolments-{}", Uuid::new_v4()));
    let (current, old) = (Uuid::new_v4(), Uuid::new_v4());
    let roots = ["state", "staging", "book"].map(|name| scratch.join(name));
    for root in &roots {
        fs::create_dir_all(root.join(current.to_string())).expect("current folder");
        fs::create_dir_all(root.join(old.to_string()).join("owners")).expect("old folder");
        fs::write(root.join(old.to_string()).join("owners").join("x"), b"x").expect("old file");
        fs::create_dir_all(root.join("not-an-id")).expect("foreign folder");
    }
    fs::write(roots[0].join(Uuid::new_v4().to_string()), b"a file").expect("foreign file");
    let absent = scratch.join("absent");
    let paths: Vec<&std::path::Path> = roots
        .iter()
        .map(|root| root.as_path())
        .chain([absent.as_path()])
        .collect();

    // Act
    let removed = clear_old_enrolments(current, &paths).expect("cleared");

    // Assert
    assert_eq!(removed, 3);
    for root in &roots {
        assert!(root.join(current.to_string()).is_dir());
        assert!(!root.join(old.to_string()).exists());
        assert!(root.join("not-an-id").is_dir());
    }
    assert_eq!(fs::read_dir(&roots[0]).expect("state root").count(), 3);
    fs::remove_dir_all(&scratch).expect("scratch removed");
}
