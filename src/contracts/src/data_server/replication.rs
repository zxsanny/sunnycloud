//! `ReplicationAccess`: one replication login and one slot per data server (D8). Main server role.

use std::fmt;

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::common::Fault;

/// A data server's own replication login. The password goes into its sealed bundle and nowhere else; it is
/// never stored on the main server or logged. `Debug` prints a placeholder for it.
pub struct ReplicationLogin {
    pub login_name: String,
    pub slot_name: String,
    pub password: Zeroizing<String>,
}

impl fmt::Debug for ReplicationLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplicationLogin")
            .field("login_name", &self.login_name)
            .field("slot_name", &self.slot_name)
            .field("password", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Error)]
pub enum ReplicationAccessError {
    /// The cap on history kept for an absent data server is not set; no slot is created without it.
    #[error("history cap not set")]
    HistoryCapNotSet,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait ReplicationAccess: Send + Sync {
    /// Creates the login and the slot of one data server. Refused while the history cap
    /// (`max_slot_wal_keep_size`) is unbounded. Idempotent: a second call replaces the password.
    async fn create(
        &self,
        data_server_id: Uuid,
    ) -> Result<ReplicationLogin, ReplicationAccessError>;

    /// Ends its replication connections and removes its login and slot; a removed one is not an error.
    async fn remove(&self, data_server_id: Uuid) -> Result<(), ReplicationAccessError>;
}
