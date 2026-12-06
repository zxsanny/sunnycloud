//! `KeyDelivery`: the sealed key bundle and the rotation gate (D11). Main server role.

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::admin::Actor;
use crate::common::Fault;

/// The key ring with ids, the current id, the key check file and the takeover secrets, sealed to one data
/// server's public key. Only that data server's private key opens it, so `sealed` may cross a proxy that ends
/// TLS. `Debug` prints the version only.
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

/// Whether master key `key_id` may become current: every enrolled data server (waiting and revoked ones do not
/// count) confirmed holding it (`missing` empty), or the admin overrode the gate for this key. The override is kept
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

    /// Records the bundle version the data server opened and the key ids it now holds.
    async fn confirm(
        &self,
        data_server_id: Uuid,
        version: i64,
        key_ids: &[i16],
    ) -> Result<(), KeyDeliveryError>;

    async fn gate(&self, key_id: i16) -> Result<KeyGate, KeyDeliveryError>;

    /// Lets `key_id` become current although `missing` data servers do not hold it; they count files under it
    /// as waiting for the key, never as damaged. Stored per key id and audited; overriding twice is not an error.
    async fn override_gate(&self, actor: &Actor, key_id: i16) -> Result<KeyGate, KeyDeliveryError>;
}
