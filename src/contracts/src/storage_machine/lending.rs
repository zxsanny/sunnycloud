//! Who lends which computer, and how that computer proves who it is.

use async_trait::async_trait;
use sc_clock::Timestamp;
use sc_ids::RawToken;
use thiserror::Error;
use uuid::Uuid;

use crate::admin::Actor;
use crate::common::Fault;
use crate::identity::Principal;

use super::copies::LentSpace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageMachineState {
    /// Added on the Account page; its join code has not been exchanged yet.
    WaitingForJoin,
    Joined,
    /// Its token opens nothing but the order to erase everything.
    Removed,
}

/// One lent computer as its owner and the administrator see it. Never a hash or a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageMachineView {
    pub id: Uuid,
    /// The person who lends it; their account may be gone when the computer is `Removed`.
    pub account_id: Uuid,
    pub name: String,
    pub state: StorageMachineState,
    pub added_at: Timestamp,
    pub joined_at: Option<Timestamp>,
    pub removed_at: Option<Timestamp>,
    pub last_contact_at: Option<Timestamp>,
    /// Joined before a restore of an older main database: its token is refused and it must join again.
    pub needs_new_join: bool,
    /// What the computer reported last; `None` before its first report.
    pub space: Option<LentSpace>,
    pub copies: LentTally,
}

/// The copies on one lent computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LentTally {
    /// Files that have or get a copy there, and copies not erased yet.
    pub files: u64,
    pub proven_files: u64,
    pub proven_bytes: u64,
    /// Files it is asked to send back because too few other computers hold them. A removed computer erases after that.
    pub giving_back: u64,
}

/// What lent computers add to the space people without a limit share (AZ-4751).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LentPool {
    /// Room added now, beyond what already moved out.
    pub added_bytes: u64,
    /// Files that exist only on lent computers.
    pub moved_files: u64,
    pub moved_bytes: u64,
}

/// What a person sees of their own lending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnLending {
    /// Whether they may add a computer now; computers added earlier stay when it is taken away.
    pub may_lend: bool,
    pub machines: Vec<StorageMachineView>,
}

/// A computer just added: the one-time join code is shown once and stored only as a hash.
#[derive(Debug)]
pub struct AddedStorageMachine {
    pub id: Uuid,
    pub join_code: RawToken,
    pub join_code_expires_at: Timestamp,
}

/// The computer's own token, returned once and stored only as a hash.
#[derive(Debug)]
pub struct JoinedStorageMachine {
    pub id: Uuid,
    pub token: RawToken,
}

#[derive(Debug, Error)]
pub enum LendingError {
    /// An unknown, expired or already used join code: one answer, so it reveals nothing.
    #[error("join code not accepted")]
    JoinRefused,
    /// No such computer, one already removed, or another person's; for `allow`, no such person.
    #[error("not found")]
    NotFound,
    /// The caller may not lend, or is not an administrator where one is needed.
    #[error("forbidden")]
    Forbidden,
    /// Empty or longer than 100 characters after trimming.
    #[error("invalid name")]
    InvalidName,
    /// The person has the most computers one person may have.
    #[error("too many computers")]
    TooMany,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Adding, joining, listing and removing lent computers (decision D70). Main server role only.
#[async_trait]
pub trait StorageLending: Send + Sync {
    /// Needs a signed-in session of a person who may lend.
    async fn add(
        &self,
        person: &Principal,
        name: &str,
    ) -> Result<AddedStorageMachine, LendingError>;

    /// Exchanges a join code for the computer's token. Single use.
    async fn join(&self, join_code: &str) -> Result<JoinedStorageMachine, LendingError>;

    /// Counts one join the route refused before it called `join`, like a refused `join`.
    fn note_refused_join(&self);

    /// The caller's own computers, removed ones included.
    async fn own(&self, person: &Principal) -> Result<OwnLending, LendingError>;

    /// Removes the caller's own computer; another person's is `NotFound`. One that never joined is deleted.
    async fn remove_own(&self, person: &Principal, machine_id: Uuid) -> Result<(), LendingError>;

    /// Every lent computer, for an administrator.
    async fn all(&self, actor: &Actor) -> Result<Vec<StorageMachineView>, LendingError>;

    /// For an administrator.
    async fn pool(&self, actor: &Actor) -> Result<LentPool, LendingError>;

    /// Removes any computer, for an administrator.
    async fn remove(&self, actor: &Actor, machine_id: Uuid) -> Result<(), LendingError>;

    /// The people who may lend, for an administrator.
    async fn allowed(&self, actor: &Actor) -> Result<Vec<Uuid>, LendingError>;

    /// Lets a person lend or stops them adding more computers.
    async fn allow(&self, actor: &Actor, account: Uuid, may_lend: bool)
    -> Result<(), LendingError>;
}

/// An authenticated lent computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageMachineIdentity {
    pub id: Uuid,
    /// The computer was removed: the only answer it may get is the order to erase everything.
    pub removed: bool,
}

#[derive(Debug, Error)]
pub enum StorageMachineAuthError {
    /// One variant for every cause: no token, an unknown one, any other credential, a computer that joined before a
    /// restore, one whose owner is not active. It never means that the computer should erase anything.
    #[error("forbidden")]
    Forbidden,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Checked on every request of a lent computer. Records the last contact.
#[async_trait]
pub trait StorageMachineAuthenticator: Send + Sync {
    async fn authenticate(
        &self,
        bearer: &str,
    ) -> Result<StorageMachineIdentity, StorageMachineAuthError>;
}
