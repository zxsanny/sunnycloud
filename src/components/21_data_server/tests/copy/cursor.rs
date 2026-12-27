//! Where a step stops and the next one continues: a step looks at no more listed files than its scan budget, and the
//! cursor is never moved past a file the step handed to 04 but could not count, so the next step tries it first.

use std::sync::{Arc, Mutex, PoisonError};

use contracts::{
    BlobError, BlobRef, ByteRange, ByteStream, OfferOutcome, StoredBlobs, StoredCheck, VolumeUsage,
    async_trait,
};
use sunnycloud_data_server::{CopyEngine, CopyPorts, CopySettings};
use uuid::Uuid;

use crate::copy::support::{DataServer, Env, data, settings};

/// The data server's real 04 volume, except that `offer` of the files listed in `refuse` is refused for space.
/// Every file offered is recorded, in order.
struct RefusingSpace {
    inner: Arc<dyn StoredBlobs>,
    refuse: Mutex<Vec<Uuid>>,
    offered: Mutex<Vec<Uuid>>,
}

impl RefusingSpace {
    fn refusing(&self) -> std::sync::MutexGuard<'_, Vec<Uuid>> {
        self.refuse.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn offered(&self) -> std::sync::MutexGuard<'_, Vec<Uuid>> {
        self.offered.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl StoredBlobs for RefusingSpace {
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
        self.offered().push(blob.blob_id);
        if self.refusing().contains(&blob.blob_id) {
            return Err(BlobError::NoSpace);
        }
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

fn engine_over(env: &Env, ds: &DataServer, stored: Arc<dyn StoredBlobs>) -> CopyEngine {
    let ports = CopyPorts {
        link: ds.link.clone(),
        stored,
        replica: env.api.clone(),
        space: ds.gauge.clone(),
        clock: env.clock.clone(),
    };
    CopyEngine::new(ds.id, &ds.staging, &ds.book, ports, settings())
}

#[tokio::test]
async fn a_step_stops_after_its_scan_budget_and_the_next_one_continues_from_there() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let mut files = Vec::new();
    for seed in 60..65 {
        files.push(env.committed(&data(seed, 20_000)).await);
    }
    files.sort();
    let engine = env.engine(
        &ds,
        CopySettings {
            scan_budget: 2,
            ..settings()
        },
    );

    // Act
    let mut steps = Vec::new();
    for _ in 0..3 {
        ds.link.clear_ranges();
        let step = engine.copy_step(100).await.expect("copy step");
        // Two lanes fetch at once, so the order within a step is not fixed.
        let mut fetched = ds.link.fetched_ids();
        fetched.sort();
        steps.push((step.verified, fetched));
    }
    let calls_before = ds.link.state().wanted_calls;
    let over_held = engine.copy_step(100).await.expect("a step over held files");
    let calls_over_held = ds.link.state().wanted_calls - calls_before;

    // Assert
    assert_eq!(
        steps,
        vec![
            (2, files[0..2].to_vec()),
            (2, files[2..4].to_vec()),
            (1, files[4..5].to_vec()),
        ]
    );
    assert_eq!(over_held.verified, 0);
    assert_eq!(calls_over_held, 1, "held files count toward the budget");
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_file_04_refuses_for_space_is_the_first_one_tried_in_the_next_step_after_room_is_made() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let mut files = [
        env.committed(&data(66, 20_000)).await,
        env.committed(&data(67, 20_000)).await,
        env.committed(&data(68, 20_000)).await,
    ];
    files.sort();
    let stored = Arc::new(RefusingSpace {
        inner: ds.stored.clone(),
        refuse: Mutex::new(vec![files[1]]),
        offered: Mutex::new(Vec::new()),
    });
    let engine = engine_over(&env, &ds, stored.clone());
    let refused = engine.copy_step(100).await.expect("step with a refusal");
    stored.refusing().clear();
    stored.offered().clear();
    ds.link.clear_ranges();

    // Act
    let next = engine.copy_step(100).await.expect("step with room");

    // Assert
    assert_eq!((refused.verified, refused.waiting_for_space), (2, 1));
    assert!(refused.stopped_full);
    assert_eq!(next.verified, 1);
    assert_eq!(
        *stored.offered(),
        vec![files[1]],
        "tried first, and only it"
    );
    assert!(
        ds.link.fetched_ids().is_empty(),
        "its staged bytes were kept, nothing is fetched again"
    );
    for blob_id in files {
        assert!(ds.holds(&env, blob_id).await);
    }
    drop((engine, stored, ds));
    env.finish().await;
}
