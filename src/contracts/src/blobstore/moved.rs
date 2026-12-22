//! `MovedFiles`: files that leave this server's disk because computers of two people hold them (AZ-4746, D66).

use async_trait::async_trait;
use sc_clock::Timestamp;
use sc_db::DbTx;
use uuid::Uuid;

use super::error::BlobError;
use super::registry::BlobRegistryError;

/// The bytes files may take on the main disk, all of them and those still free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainRoom {
    pub total: u64,
    pub free: u64,
}

/// What a computer's own bytes say about its copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyCheck {
    Right,
    /// Its proof is ended.
    Wrong,
    /// The computer did not answer: no verdict.
    Unreachable,
}

/// The one way a file leaves the main disk while it is still wanted: `mark_in_tx`, commit, `drop_file`. Whoever marks has
/// proven in the same transaction that the file is safe elsewhere.
#[async_trait]
pub trait MovedFiles: Send + Sync {
    async fn room(&self) -> Result<MainRoom, BlobError>;

    /// Marks a committed, undamaged file that is not moved out yet; `false` leaves it as it is.
    async fn mark_in_tx(
        &self,
        tx: &mut DbTx,
        blob_id: Uuid,
        now: Timestamp,
    ) -> Result<bool, BlobRegistryError>;

    /// Deletes the file of a marked blob. Without the committed mark nothing is deleted. After a failure the mark is
    /// taken back while the file is still there.
    async fn drop_file(&self, blob_id: Uuid) -> Result<(), BlobError>;

    /// Reads eight random chunks of a file from one computer that holds a copy and verifies them. The file may still be here.
    async fn check_copy(&self, blob_id: Uuid, machine_id: Uuid) -> Result<CopyCheck, BlobError>;

    /// Marks the committed files among `blob_ids` that are absent from the disk, although nothing says they moved out (an
    /// older database was restored, or a disk was replaced), as unavailable. Returns how many.
    async fn mark_absent(&self, blob_ids: &[Uuid], now: Timestamp) -> Result<u64, BlobError>;

    /// Whether a file of `stored_len` bytes that comes back fits above the free-space floor, staged and installed. The
    /// space limit does not count: a file is safer here than nowhere.
    async fn fits_back(&self, stored_len: u64) -> Result<bool, BlobError>;

    /// The computers whose reading connection is open now.
    fn connected(&self) -> Vec<Uuid>;

    /// Takes the mark from every blob whose file is on the disk (the server stopped before the deletion). Returns how many.
    async fn settle(&self) -> Result<u64, BlobError>;
}
