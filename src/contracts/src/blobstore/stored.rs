//! `StoredBlobs`: a file in its stored (encrypted) form, for copies and repairs between servers (ADR-019).

use async_trait::async_trait;
use uuid::Uuid;

use super::error::BlobError;
use crate::blob::{BlobRef, ByteRange, ByteStream};

/// The result of checking a file or a candidate against its record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredCheck {
    /// Every chunk authenticated, the last-chunk mark and the length match.
    Passed,
    /// A chunk, the last-chunk mark or the length does not match. Only this one is damage.
    Failed,
    /// The record names a master key id the local ring does not hold yet: no verdict, never damage (AC-80).
    KeyNotHeld,
}

/// The result of offering a candidate for a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferOutcome {
    /// The candidate passed and was installed atomically and durably.
    Installed,
    /// A held copy passes its own check; it was kept and the candidate dropped.
    KeptHeld,
    /// The candidate failed; nothing changed.
    Rejected,
    /// The key is not held yet; nothing was installed as counted and nothing held was removed.
    KeyNotHeld,
}

#[async_trait]
pub trait StoredBlobs: Send + Sync {
    /// The stored length of a file; `BlobMissing` when absent.
    async fn stored_len(&self, blob_id: Uuid) -> Result<u64, BlobError>;

    /// The stored bytes, whole or one range of them; nothing is decrypted to disk. A range past the end is
    /// `RangeNotSatisfiable`.
    async fn open_stored(
        &self,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, BlobError>;

    /// Checks the held file against `blob`'s record.
    async fn check_held(&self, blob: &BlobRef) -> Result<StoredCheck, BlobError>;

    /// Stages `body`, checks it against `blob`'s record and installs it only if it passes and no held copy
    /// passes. A cut offer leaves nothing that counts as present.
    async fn offer(
        &self,
        blob: &BlobRef,
        stored_len: u64,
        body: ByteStream,
    ) -> Result<OfferOutcome, BlobError>;
}
