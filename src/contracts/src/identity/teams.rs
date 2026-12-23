use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// An account nobody signs in to (ADR-022): its folder is shared with its people through `node_shares`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamAccount {
    pub id: Uuid,
    pub name: String,
    pub created_at: Timestamp,
}

#[derive(Debug, Error)]
pub enum TeamAccountError {
    /// Unknown, not a team, or not active.
    #[error("not found")]
    NotFound,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Team accounts as 07 manages them; 07 authorizes, 01 keeps the rows.
#[async_trait]
pub trait TeamAccounts: Send + Sync {
    /// A new active team named `name`, with the rows of every account lifecycle hook, in one transaction.
    async fn create(&self, name: &str) -> Result<Uuid, TeamAccountError>;

    /// The active teams, by name.
    async fn list(&self) -> Result<Vec<TeamAccount>, TeamAccountError>;

    /// An active team.
    async fn get(&self, team: Uuid) -> Result<TeamAccount, TeamAccountError>;

    async fn rename(&self, team: Uuid, name: &str) -> Result<(), TeamAccountError>;
}
