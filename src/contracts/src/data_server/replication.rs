//! `ReplicationAccess`: one replication login and one slot per data server (D8). Main server role.

use std::fmt;

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// A data server's own replication login and slot. The login has no usable password until
/// [`ReplicationAccess::set_verifier`] gives it one (D21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicationLogin {
    pub login_name: String,
    pub slot_name: String,
}

/// The SCRAM-SHA-256 verifier of a replication password (`SCRAM-SHA-256$<iterations>:<salt>$<StoredKey>:<ServerKey>`),
/// made in Rust from a fresh password that travels only in the sealed bundle. A verifier cannot log in by itself; the
/// main server keeps one only while its bundle waits for the data server's confirmation (D21). `Debug` prints a
/// placeholder.
pub struct ScramVerifier(pub String);

impl fmt::Debug for ScramVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ScramVerifier(<redacted>)")
    }
}

#[derive(Debug, Error)]
pub enum ReplicationAccessError {
    /// The cap on history kept for an absent data server is not set; no slot is created without it.
    #[error("history cap not set")]
    HistoryCapNotSet,
    /// The data server has no replication login (never created, or removed at revoke); `set_verifier` never
    /// creates one.
    #[error("replication login absent")]
    LoginAbsent,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait ReplicationAccess: Send + Sync {
    /// Creates the login (without a usable password) and the slot of one data server. Refused while the history cap
    /// (`max_slot_wal_keep_size`) is unbounded. Idempotent.
    async fn create(
        &self,
        data_server_id: Uuid,
    ) -> Result<ReplicationLogin, ReplicationAccessError>;

    /// Sets the login's password to the one `verifier` was made from. Re-password only: an absent login is
    /// `LoginAbsent` and is not created, so a revoked data server is never revived. Running replication connections
    /// stay up; the next login needs the new password.
    async fn set_verifier(
        &self,
        data_server_id: Uuid,
        verifier: &ScramVerifier,
    ) -> Result<(), ReplicationAccessError>;

    /// Ends its replication connections and removes its login and slot; a removed one is not an error.
    async fn remove(&self, data_server_id: Uuid) -> Result<(), ReplicationAccessError>;
}
