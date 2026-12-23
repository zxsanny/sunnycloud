use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// A user of the server as other users see them: no email and no role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
    /// When the account was made, to tell people with one name apart: `None` while no other account has this name.
    pub joined_at: Option<Timestamp>,
}

#[derive(Debug, Error)]
pub enum PeopleError {
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Names of the server's users, so that a person can be picked to share with (ADR-020).
#[async_trait]
pub trait PeopleDirectory: Send + Sync {
    /// Active users other than `caller` whose name contains `text` in any case, by name, at most 20. An empty
    /// `text` matches everyone.
    async fn find(&self, caller: Uuid, text: &str) -> Result<Vec<Person>, PeopleError>;

    /// The accounts among `ids`, in any state and in no order; an unknown id is left out. `caller` is the account the
    /// read runs for.
    async fn describe(&self, caller: Uuid, ids: &[Uuid]) -> Result<Vec<Person>, PeopleError>;

    /// Where the server writes to `account` (AZ-4758): the verified address of the identity they signed in with last.
    /// For a mail of the server only, never for another user's eyes.
    async fn mail_address(&self, account: Uuid) -> Result<Option<String>, PeopleError>;
}
