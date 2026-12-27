//! AZ-4744: a file the main server lost or found damaged comes back from a lent computer that holds a proven copy.

use std::sync::Arc;

use contracts::{
    LentFile, PieceOutcome, RepairIntake, RepairIntakeError, RepairOutcome, StorageLending,
};
use uuid::Uuid;

use crate::lent::link::body;
use crate::lent::support::{Machine, Site, data};
use sunnycloud_blobstore::blob_path;

type Answer = Result<PieceOutcome, RepairIntakeError>;

const REJECTED: PieceOutcome = PieceOutcome::Finished(RepairOutcome::Rejected);
const REPAIRED: PieceOutcome = PieceOutcome::Finished(RepairOutcome::Repaired);

impl Site {
    /// A file with proven copies on two computers of two people.
    pub async fn copied_twice(&self, seed: u64) -> (Uuid, Machine, Machine) {
        let (mut one, mut two) = (self.machine().await, self.machine().await);
        let blob_id = self.env.committed(&data(seed, 150_000)).await;
        self.step().await;
        self.sync(&mut one).await;
        self.sync(&mut two).await;
        assert_eq!((self.proven(&one).await, self.proven(&two).await), (1, 1));
        (blob_id, one, two)
    }

    pub fn main_file(&self, blob_id: Uuid) -> std::path::PathBuf {
        blob_path(&self.env.scratch.join("main").join("volume"), blob_id)
    }

    /// The main server's own file has one changed byte, and it knows.
    pub async fn damage(&self, blob_id: Uuid) {
        let path = self.main_file(blob_id);
        let mut bytes = std::fs::read(&path).expect("stored file");
        bytes[70_000] ^= 1;
        std::fs::write(path, bytes).expect("damaged file");
        self.env.mark_unavailable(blob_id).await;
    }

    /// Offers `bytes` as the whole of `blob_id`, stating `stored_len`.
    async fn offer(
        &self,
        from: &Machine,
        blob_id: Uuid,
        stored_len: usize,
        bytes: &[u8],
    ) -> Answer {
        self.intake
            .offer_piece(from.id, blob_id, stored_len as u64, 0, body(bytes))
            .await
    }

    fn staged(&self, from: &Machine) -> bool {
        let offers = self.env.scratch.join("main").join("offers");
        std::fs::read_dir(offers.join(from.id.to_string()))
            .is_ok_and(|mut folder| folder.next().is_some())
    }
}

fn asked(offer: &[LentFile]) -> Vec<Uuid> {
    offer.iter().map(|file| file.blob_id).collect()
}

#[tokio::test]
async fn a_damaged_file_is_asked_for_and_replaced_only_by_the_right_bytes() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.copied_twice(1).await;
    let whole = one.files[&blob_id].clone();
    let before = site.work(&one).await.offer.len();
    site.damage(blob_id).await;
    let mut forged = whole.clone();
    forged[90_000] ^= 1;

    // Act
    let both_asked = [site.work(&one).await.offer, site.work(&two).await.offer];
    let bad = site.offer(&one, blob_id, forged.len(), &forged).await;
    let asked_after_bad = [site.work(&one).await.offer, site.work(&two).await.offer];
    let main_after_bad = std::fs::read(site.main_file(blob_id)).expect("stored file");
    let good = site.offer(&two, blob_id, whole.len(), &whole).await;
    let late = site.offer(&two, blob_id, whole.len(), &whole).await;

    // Assert
    assert_eq!(before, 0);
    assert_eq!(
        both_asked.map(|offer| asked(&offer)),
        [[blob_id], [blob_id]]
    );
    assert_eq!(bad.expect("decided"), REJECTED);
    assert_eq!(
        asked_after_bad.map(|offer| asked(&offer)),
        [vec![], vec![blob_id]]
    );
    assert_ne!(main_after_bad, whole);
    assert_eq!(good.expect("decided"), REPAIRED);
    assert_eq!(
        std::fs::read(site.main_file(blob_id)).expect("stored file"),
        whole
    );
    assert!(matches!(late, Err(RepairIntakeError::NotEligible)));
    site.finish().await;
}

#[tokio::test]
async fn a_length_the_file_does_not_have_is_refused_before_a_byte_is_kept() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.copied_twice(1).await;
    let whole = one.files[&blob_id].clone();
    let len = whole.len();
    site.damage(blob_id).await;

    // Act
    let short = site.offer(&one, blob_id, len - 1, &whole[..len - 1]).await;
    let staged_after_short = site.staged(&one);
    let started = site.offer(&two, blob_id, len, &whole[..50_000]).await;
    let grown = site
        .intake
        .offer_piece(two.id, blob_id, 1 << 40, 50_000, body(&whole[50_000..]))
        .await;

    // Assert
    assert_eq!(short.expect("decided"), REJECTED);
    assert!(!staged_after_short);
    assert_eq!(
        started.expect("taken"),
        PieceOutcome::Staged { received: 50_000 }
    );
    assert_eq!(grown.expect("decided"), REJECTED);
    assert!(!site.staged(&two));
    site.finish().await;
}

#[tokio::test]
async fn only_a_computer_that_holds_a_copy_may_repair_also_a_removed_one() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.copied_twice(1).await;
    let whole = one.files[&blob_id].clone();
    let stranger = site.machine().await;
    site.damage(blob_id).await;
    let started = site
        .offer(&one, blob_id, whole.len(), &whole[..50_000])
        .await;

    // Act
    site.lending
        .remove_own(&one.owner, one.id)
        .await
        .expect("removed");
    let removed = site
        .intake
        .offer_piece(
            one.id,
            blob_id,
            whole.len() as u64,
            50_000,
            body(&whole[50_000..]),
        )
        .await;
    let unknown = site.offer(&stranger, blob_id, whole.len(), &whole).await;
    let as_data_server = site
        .env
        .main
        .intake
        .offer_piece(two.id, blob_id, whole.len() as u64, 0, body(&whole))
        .await;

    // Assert
    assert!(started.is_ok());
    for refused in [unknown, as_data_server] {
        assert!(matches!(refused, Err(RepairIntakeError::NotEligible)));
    }
    assert_eq!(removed.expect("decided"), REPAIRED);
    assert!(!site.staged(&one) && !site.staged(&stranger));
    site.finish().await;
}

#[tokio::test]
async fn a_computer_that_stops_half_way_holds_back_no_other() {
    // Arrange
    let site = Arc::new(Site::new().await);
    let (blob_id, one, two) = site.copied_twice(1).await;
    let whole = one.files[&blob_id].clone();
    site.damage(blob_id).await;
    let len = whole.len() as u64;
    let slow_site = Arc::clone(&site);
    let slow = tokio::spawn(async move {
        let never = Box::pin(futures_util::stream::pending());
        slow_site
            .intake
            .offer_piece(one.id, blob_id, len, 0, never)
            .await
    });
    tokio::task::yield_now().await;

    // Act
    let other = site.offer(&two, blob_id, whole.len(), &whole).await;

    // Assert
    assert_eq!(other.expect("decided"), REPAIRED);
    slow.abort();
    assert!(slow.await.is_err_and(|ended| ended.is_cancelled()));
    Arc::into_inner(site)
        .expect("the only holder")
        .finish()
        .await;
}
