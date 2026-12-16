use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// A user of the server as other users see them: no email, role or date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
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
}
