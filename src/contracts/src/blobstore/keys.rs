//! `MasterKeyring`, `KeyringTransfer`, `EpochMarker` and `BlobInventory`.

use std::fmt;

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::error::KeyError;
use crate::common::Fault;

/// A master key candidate as read from a file; its length is checked by the provider. `Debug` prints a
/// placeholder.
pub struct MasterKey(pub Vec<u8>);

impl fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MasterKey(<redacted>)")
    }
}

/// The verified ring as the caller may see it: key ids only, never key material.
/// Material leaves 04 only sealed to a data server, through [`KeyringTransfer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyring {
    pub current_key_id: i16,
    pub key_ids: Vec<i16>,
}

#[async_trait]
pub trait MasterKeyring: Send + Sync {
    /// Any error stops the server before it binds a listener.
    async fn load_and_verify(&self) -> Result<Keyring, KeyError>;

    /// Unwraps a sample of committed blobs with the candidate before writing `.keycheck`; a failure writes
    /// nothing.
    async fn init_key_check(&self, candidate: &MasterKey) -> Result<(), KeyError>;

    /// Re-wraps up to `n` rows in short transactions and returns how many; never rewrites files.
    async fn rewrap_batch(&self, from_id: i16, to_id: i16, n: u32) -> Result<u64, KeyError>;
}

#[derive(Debug, Error)]
pub enum EpochMarkerError {
    #[error("epoch marker i/o failure")]
    Io(#[source] Fault),
}

/// The only access to the `.epoch` marker on the blob volume.
#[async_trait]
pub trait EpochMarker: Send + Sync {
    /// Atomic: after a crash `read` returns the old or the new value.
    async fn write(&self, epoch: i64) -> Result<(), EpochMarkerError>;

    /// An absent marker is `None`.
    async fn read(&self) -> Result<Option<i64>, EpochMarkerError>;
}

#[derive(Debug, Error)]
pub enum InventoryError {
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait BlobInventory: Send + Sync {
    /// Ids of committed blobs whose file is absent, checked at a throttled rate; repeated calls cover all
    /// committed rows.
    async fn find_missing(&self, batch: u32) -> Result<Vec<Uuid>, InventoryError>;
}

/// The length of a data server's public key: an X-Wing encapsulation key (ML-KEM-768 + X25519, D17).
pub const RECIPIENT_PUBLIC_KEY_LEN: usize = 1_216;

/// The key ring sealed to one data server's public key (ADR-019 D11, HPKE with X-Wing per D17): every master key
/// with its id, the current id and the key check file. 04 seals and opens it, so key bytes never leave 04 unsealed.
/// `Debug` prints a placeholder.
pub struct SealedRing(pub Vec<u8>);

impl fmt::Debug for SealedRing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SealedRing(<sealed>)")
    }
}

/// A data server's private key as 21 holds it: the 32-byte X-Wing seed the whole private key is derived from (D17),
/// lent to 04 to open a sealed ring; wiped when dropped. `Debug` prints a placeholder.
pub struct RecipientSecret(pub Zeroizing<[u8; 32]>);

impl fmt::Debug for RecipientSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecipientSecret(<redacted>)")
    }
}

#[derive(Debug, Error)]
pub enum KeyTransferError {
    /// The sealed ring does not open with this secret, or is malformed; nothing was written.
    #[error("sealed ring rejected")]
    Rejected,
    /// The sealed ring holds other key material for a key id this server already holds, as its own key check file
    /// shows; nothing was replaced.
    #[error("key check mismatch")]
    KeyCheckMismatch,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Moving the master key ring to a data server without key bytes ever leaving 04 unsealed (ADR-019 D11).
#[async_trait]
pub trait KeyringTransfer: Send + Sync {
    /// Main server: the loaded ring and the key check file, sealed to `recipient`.
    async fn seal_ring(
        &self,
        recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
    ) -> Result<SealedRing, KeyTransferError>;

    /// Data server: opens `sealed`, checks every key id it already holds against its own key check file (the
    /// anchor), adds the new ids and writes the key files and the key check file atomically; old ids are kept.
    /// Returns the ring as held afterwards; the new keys are loaded at the next start.
    async fn install_sealed_ring(
        &self,
        sealed: &SealedRing,
        recipient: &RecipientSecret,
    ) -> Result<Keyring, KeyTransferError>;
}
