//! `StoredAnswers`: what the holder of an undamaged copy of a stored file must answer (decision D68).

use async_trait::async_trait;

use super::error::BlobError;
use crate::blob::BlobRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredAnswer {
    /// HMAC-SHA-256 under the question's key over every stored byte, each chunk authenticated in the same pass.
    Digest([u8; 32]),
    /// The own file does not match its record: no answer, and no verdict about anybody's copy.
    OwnFileDamaged,
    /// The record names a master key the ring does not hold: no verdict (AC-80).
    KeyNotHeld,
}

#[async_trait]
pub trait StoredAnswers: Send + Sync {
    /// The length of the stored form of a file of `size` plaintext bytes.
    fn stored_len_of(&self, size: i64) -> Result<u64, BlobError>;

    /// The answer worked out from this server's own file; `BlobMissing` when it has none.
    async fn answer(&self, blob: &BlobRef, key: &[u8; 32]) -> Result<StoredAnswer, BlobError>;
}
