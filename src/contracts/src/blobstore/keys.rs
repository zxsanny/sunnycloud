//! `MasterKeyring`, `KeyringTransfer`, `EpochMarker` and `BlobInventory`.

use std::fmt;

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::error::{BlobError, KeyError};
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

/// A small secret sealed under a master key, such as a person's Google refresh token (AZ-4722). The caller stores both
/// fields and hands them back to [`SecretSealer::open`]. `Debug` prints the key id and the length only.
#[derive(Clone, PartialEq, Eq)]
pub struct SealedSecret {
    pub bytes: Vec<u8>,
    pub master_key_id: i16,
}

impl fmt::Debug for SealedSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealedSecret")
            .field("master_key_id", &self.master_key_id)
            .field("len", &self.bytes.len())
            .finish()
    }
}

/// Seals and opens small secrets with the installation's master key: one XChaCha20-Poly1305 call, the caller's
/// `aad` binding the secret to its owner. The key material never leaves 04, and nothing is cached.
pub trait SecretSealer: Send + Sync {
    /// Under the current master key. `KeyUnavailable` while no ring is loaded.
    fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Result<SealedSecret, BlobError>;

    /// `KeyUnavailable` for a key id the loaded ring does not hold, another `aad`, or damaged bytes.
    fn open(&self, aad: &[u8], sealed: &SealedSecret) -> Result<Zeroizing<Vec<u8>>, BlobError>;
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

/// One data server's sealed bundle (ADR-019 D11, D17, D19): every master key with its id, the current id, the key
/// check file and the bytes the caller added (21's replication password, certificate fingerprint and takeover
/// secrets), in one HPKE X-Wing seal to that server's public key whose `info` binds the data server id and the bundle
/// version. 04 is the only component that seals and opens it, so key bytes never leave 04 unsealed. `Debug` prints a
/// placeholder.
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
    /// The bundle does not open with this secret and context, or is malformed; nothing was written.
    #[error("sealed ring rejected")]
    Rejected,
    /// The sealed ring holds other key material for a key id this server already holds, as its own key check file
    /// shows; nothing was replaced.
    #[error("key check mismatch")]
    KeyCheckMismatch,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// What a bundle is bound to: a bundle opens only with the same data server id and version it was sealed with, so a
/// bundle for another server, or one whose clear version was changed, is `Rejected` (D19).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SealContext {
    pub data_server_id: Uuid,
    pub version: i64,
}

/// An installed bundle: the key ids the running keyring now holds (loaded in place, D20), and the caller's own bytes
/// from the bundle, wiped when dropped. `Debug` prints the key ids only.
pub struct InstalledRing {
    pub keyring: Keyring,
    pub extra: Zeroizing<Vec<u8>>,
}

impl fmt::Debug for InstalledRing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InstalledRing")
            .field("keyring", &self.keyring)
            .field("extra", &"<redacted>")
            .finish()
    }
}

/// Moving the master key ring and a data server's other secrets to it without key bytes ever leaving 04 unsealed
/// (ADR-019 D11). 04 holds the only implementation of the sealing suite (D17, D19; `layering.py` bans `hpke`
/// elsewhere).
#[async_trait]
pub trait KeyringTransfer: Send + Sync {
    /// A new data server key pair: the 32-byte X-Wing seed and its public key. Stateless.
    fn new_recipient(
        &self,
    ) -> Result<(RecipientSecret, [u8; RECIPIENT_PUBLIC_KEY_LEN]), KeyTransferError>;

    /// Whether `public` is a public key the sealing suite accepts (checked at enrolment). Stateless.
    fn check_recipient(&self, public: &[u8; RECIPIENT_PUBLIC_KEY_LEN]) -> bool;

    /// The key ids of the ring loaded at this moment, never key material; `None` before a load succeeded. On the main
    /// server the newest id is the key that becomes current next (21's rotation gate on the admin page reads it).
    fn loaded_ring(&self) -> Option<Keyring>;

    /// Main server: the loaded ring, the key check file and `extra`, sealed to `recipient` and bound to `context`.
    async fn seal_ring(
        &self,
        recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
        context: &SealContext,
        extra: &[u8],
    ) -> Result<SealedRing, KeyTransferError>;

    /// Data server: opens `sealed` for `context`, checks every key id it already holds against its own key check file
    /// (the anchor), adds the new ids and writes the key files and the key check file atomically (old ids are kept;
    /// a known id's lost key file is restored), then reloads the running ring from the committed folder (D20).
    /// Returns the ids now loaded and the caller's bytes. Any refusal writes nothing; a reload failure keeps the ring
    /// that was loaded and is `Unexpected`.
    async fn install_sealed_ring(
        &self,
        sealed: &SealedRing,
        recipient: &RecipientSecret,
        context: &SealContext,
    ) -> Result<InstalledRing, KeyTransferError>;
}
