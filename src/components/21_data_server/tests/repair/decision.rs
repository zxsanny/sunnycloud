//! Cumulative review of batches 167 to 170: the main server's decision on a complete offer. A decision that failed
//! (here 04's `offer`, as an i/o error or a timeout during verification would) keeps every staged byte, and the next
//! pass ends in `Repaired` (AZ-4516 AC-3, AZ-4515 AC-1); the opening empty piece alone asks for it, and a sender told
//! that every byte is staged asks with an empty piece at the end. A request dropped while the main server decides
//! still installs the file and writes its `blob_repaired` row.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use contracts::{
    BlobError, BlobRef, ByteRange, ByteStream, OfferOutcome, PieceOutcome, RepairIntake as _,
    StoredBlobs, StoredCheck, VolumeUsage, async_trait,
};
use sunnycloud_blobstore::FileStoredBlobs;
use sunnycloud_data_server::{CopyEngine, CopyPorts, MainRepairIntake};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::repair::copy_support::{DataServer, Env, data, settings};
use crate::repair::link::{FakeLink, body};
use crate::repair::support::{
    copy_all, copy_file, damage_main, main_file, main_staged, main_whole, marked, on_disk, repair,
    repaired_rows,
};

/// The main server's volume, whose `offer` fails once when told to, or waits for the test before it starts.
struct Deciding {
    volume: Arc<FileStoredBlobs>,
    fail_next: AtomicBool,
    entered: Notify,
    release: Notify,
    hold: bool,
}

impl Deciding {
    fn over(env: &Env, fail_next: bool, hold: bool) -> Arc<Self> {
        Arc::new(Deciding {
            volume: Arc::clone(&env.main.stored),
            fail_next: AtomicBool::new(fail_next),
            entered: Notify::new(),
            release: Notify::new(),
            hold,
        })
    }
}

#[async_trait]
impl StoredBlobs for Deciding {
    async fn stored_len(&self, blob_id: Uuid) -> Result<u64, BlobError> {
        self.volume.stored_len(blob_id).await
    }

    async fn open_stored(
        &self,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, BlobError> {
        self.volume.open_stored(blob_id, range).await
    }

    async fn check_held(&self, blob: &BlobRef) -> Result<StoredCheck, BlobError> {
        self.volume.check_held(blob).await
    }

    async fn offer(
        &self,
        blob: &BlobRef,
        stored_len: u64,
        body: ByteStream,
    ) -> Result<OfferOutcome, BlobError> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(BlobError::Io("verification cut".into()));
        }
        if self.hold {
            self.entered.notify_one();
            self.release.notified().await;
        }
        self.volume.offer(blob, stored_len, body).await
    }

    async fn volume_usage(&self) -> Result<VolumeUsage, BlobError> {
        self.volume.volume_usage().await
    }

    async fn held_ids(&self, after: Option<Uuid>, limit: u32) -> Result<Vec<Uuid>, BlobError> {
        self.volume.held_ids(after, limit).await
    }

    async fn remove_held(&self, blob_id: Uuid) -> Result<(), BlobError> {
        self.volume.remove_held(blob_id).await
    }
}

/// The main server's repair intake over `volume`, staging where the main server's own intake stages.
fn intake_over(env: &Env, volume: Arc<Deciding>) -> Arc<MainRepairIntake> {
    Arc::new(MainRepairIntake::new(
        env.api.clone(),
        volume,
        env.audit(),
        &env.scratch.join("main").join("offers"),
    ))
}

/// The copy engine of `server` whose link reaches `intake`.
fn engine_to(
    env: &Env,
    server: &DataServer,
    intake: Arc<MainRepairIntake>,
) -> (Arc<FakeLink>, CopyEngine) {
    let link = FakeLink::new(Arc::clone(&env.main.source), intake, server.id);
    let ports = CopyPorts {
        link: link.clone(),
        stored: server.stored.clone(),
        replica: env.api.clone(),
        space: server.gauge.clone(),
        clock: env.clock.clone(),
    };
    let engine = CopyEngine::new(server.id, &server.staging, &server.book, ports, settings());
    (link, engine)
}

#[tokio::test]
async fn after_a_failed_decision_the_opening_piece_of_the_next_pass_repairs_the_file() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(95, 120_000)).await;
    copy_all(&env, &ds).await;
    let stored = on_disk(&main_file(&env, blob_id));
    damage_main(&env, blob_id).await;
    let len = on_disk(&copy_file(&ds, blob_id)).len() as u64;
    let (link, engine) = engine_to(
        &env,
        &ds,
        intake_over(&env, Deciding::over(&env, true, false)),
    );

    // Act
    let failed = repair(&engine).await;
    let kept = main_staged(&env, ds.id, blob_id);
    link.state().pieces.clear();
    let next = repair(&engine).await;

    // Assert
    assert_eq!((failed.offered, failed.repaired), (1, 0));
    assert_eq!(kept, len, "a failed decision keeps every staged byte");
    assert_eq!(next.repaired, 1);
    assert_eq!(
        link.state().pieces,
        vec![(blob_id, 0, 0)],
        "the opening piece alone asks for the decision"
    );
    assert!(main_whole(&env, blob_id, &stored).await);
    assert!(!marked(&env, blob_id).await);
    assert_eq!(
        repaired_rows(&env).await,
        vec![(blob_id, ds.id.to_string())]
    );
    assert_eq!(main_staged(&env, ds.id, blob_id), 0, "nothing left staged");
    drop((link, engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_sender_told_every_byte_is_staged_asks_for_the_decision_with_an_empty_piece_at_the_end() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(96, 120_000)).await;
    copy_all(&env, &ds).await;
    let stored = on_disk(&main_file(&env, blob_id));
    damage_main(&env, blob_id).await;
    let len = on_disk(&copy_file(&ds, blob_id)).len() as u64;
    let (link, engine) = engine_to(
        &env,
        &ds,
        intake_over(&env, Deciding::over(&env, true, false)),
    );
    repair(&engine).await;
    link.state().pieces.clear();
    link.state().probe_answered_staged = Some(len);

    // Act
    let next = repair(&engine).await;

    // Assert
    assert_eq!(next.repaired, 1);
    assert_eq!(
        link.state().pieces,
        vec![(blob_id, 0, 0), (blob_id, len, 0)],
        "no bytes sent again, one empty piece at the end"
    );
    assert!(main_whole(&env, blob_id, &stored).await);
    assert_eq!(
        repaired_rows(&env).await,
        vec![(blob_id, ds.id.to_string())]
    );
    drop((link, engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_request_dropped_while_the_main_server_decides_still_installs_and_audits_the_repair() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(97, 90_000)).await;
    copy_all(&env, &ds).await;
    let stored = on_disk(&main_file(&env, blob_id));
    damage_main(&env, blob_id).await;
    let copy = on_disk(&copy_file(&ds, blob_id));
    let (len, split) = (copy.len() as u64, copy.len() - 1_000);
    let volume = Deciding::over(&env, false, true);
    let intake = intake_over(&env, Arc::clone(&volume));
    let first = intake
        .offer_piece(ds.id, blob_id, len, 0, body(&copy[..split]))
        .await
        .expect("first piece");
    let last = body(&copy[split..]);
    let sender = Arc::clone(&intake);
    let request = tokio::spawn(async move {
        sender
            .offer_piece(ds.id, blob_id, len, split as u64, last)
            .await
    });

    // Act
    tokio::time::timeout(Duration::from_secs(10), volume.entered.notified())
        .await
        .expect("the decision started");
    request.abort();
    let dropped = request.await;
    volume.release.notify_one();
    let mut rows = Vec::new();
    for _ in 0..200 {
        rows = repaired_rows(&env).await;
        if !rows.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Assert
    assert_eq!(
        first,
        PieceOutcome::Staged {
            received: split as u64
        }
    );
    assert!(dropped.expect_err("the request was dropped").is_cancelled());
    assert_eq!(rows, vec![(blob_id, ds.id.to_string())]);
    assert!(main_whole(&env, blob_id, &stored).await);
    assert!(!marked(&env, blob_id).await);
    assert_eq!(main_staged(&env, ds.id, blob_id), 0, "nothing left staged");
    drop((intake, volume, ds));
    env.finish().await;
}
