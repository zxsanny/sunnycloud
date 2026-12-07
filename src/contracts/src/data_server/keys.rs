//! `KeyDelivery`: the sealed key bundle and the rotation gate (D11). Main server role.

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::admin::Actor;
use crate::common::Fault;

/// The key ring with ids, the current id, the key check file, the replication password, the certificate fingerprint
/// and the takeover secrets, sealed by 04 (`KeyringTransfer`, D19) to one data server's public key and bound to its id
/// and `version`. Only that data server's private key opens it, so `sealed` may cross a proxy that ends TLS. `Debug`
/// prints the version only.
pub struct SealedBundle {
    pub version: i64,
    pub sealed: Vec<u8>,
}

impl std::fmt::Debug for SealedBundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedBundle")
            .field("version", &self.version)
            .field("sealed", &"<sealed>")
            .finish()
    }
}

/// What a confirmation did. `password_live`: the replication password of the confirmed bundle is now the login's, so
/// the data server switches to it; when false (an older or overtaken version) it keeps the password it uses (D21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirmed {
    pub password_live: bool,
}

/// Whether master key `key_id` may become current: every enrolled data server that has confirmed keys before
/// confirmed holding it (`missing` empty; waiting and revoked servers, and one that never confirmed, do not count:
/// its first bundle brings the whole ring), or the admin overrode the gate for this key. The override is kept
/// per key id (`data_server_key_overrides`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyGate {
    pub key_id: i16,
    pub missing: Vec<Uuid>,
    pub overridden: bool,
}

impl KeyGate {
    pub fn may_become_current(&self) -> bool {
        self.missing.is_empty() || self.overridden
    }
}

#[derive(Debug, Error)]
pub enum KeyDeliveryError {
    /// An unknown or revoked data server, or an unknown key id.
    #[error("not found")]
    NotFound,
    /// The caller may not administer data servers.
    #[error("forbidden")]
    Forbidden,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait KeyDelivery: Send + Sync {
    /// The current bundle sealed to this data server; fetched on every connect.
    async fn sealed_bundle(&self, data_server_id: Uuid) -> Result<SealedBundle, KeyDeliveryError>;

    /// Records the key ids the data server now holds (loaded, D20) for the bundle `version` it opened. When `version`
    /// is the bundle whose replication password is waiting, that password becomes the login's (D21); confirming the
    /// version already live again says so too (a lost reply).
    async fn confirm(
        &self,
        data_server_id: Uuid,
        version: i64,
        key_ids: &[i16],
    ) -> Result<Confirmed, KeyDeliveryError>;

    async fn gate(&self, key_id: i16) -> Result<KeyGate, KeyDeliveryError>;

    /// The gate of the newest master key id in the main server's loaded ring: the key that becomes current next (the
    /// current key when no newer one waits), so the admin sees which key waits for which data servers without naming
    /// it. A ring not loaded is `Unexpected`.
    async fn newest_gate(&self) -> Result<KeyGate, KeyDeliveryError>;

    /// Lets `key_id` become current although `missing` data servers do not hold it; they count files under it
    /// as waiting for the key, never as damaged. Stored per key id and audited; overriding twice is not an error.
    async fn override_gate(&self, actor: &Actor, key_id: i16) -> Result<KeyGate, KeyDeliveryError>;
}
