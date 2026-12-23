//! What a lent computer gets, proves and erases.

use std::fmt;

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use super::StorageMachineIdentity;
use crate::admin::Actor;
use crate::blob::{ByteRange, ByteStream};
use crate::common::Fault;

/// The most stored bytes one request may ask for: a stream already open is not cut by a removal, so it is kept short.
pub const MAX_LENT_RANGE: u64 = 64 * 1024 * 1024;

/// The most ids one report may carry.
pub const MAX_LENT_REPORT: usize = 1000;

/// What a computer says about its space, in bytes. A report alone never makes a copy count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LentSpace {
    /// The most its owner lets copies take.
    pub limit: u64,
    pub used: u64,
    /// What is still free above the room its owner keeps.
    pub free: u64,
}

/// One file as it lies on the main server, encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LentFile {
    pub blob_id: Uuid,
    pub stored_len: u64,
}

/// "Work out HMAC-SHA-256 with this key over every stored byte of this file."
#[derive(Clone, PartialEq, Eq)]
pub struct CopyQuestion {
    pub id: Uuid,
    pub blob_id: Uuid,
    pub key: [u8; 32],
}

impl fmt::Debug for CopyQuestion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CopyQuestion")
            .field("id", &self.id)
            .field("blob_id", &self.blob_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyAnswer {
    pub question_id: Uuid,
    pub digest: [u8; 32],
}

/// What a computer has to do now. Each list repeats until the computer reports it done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LentWork {
    /// The computer was removed: every copy goes, and nothing else is asked.
    EraseEverything,
    Some {
        erase: Vec<Uuid>,
        fetch: Vec<LentFile>,
        questions: Vec<CopyQuestion>,
        /// Files damaged on the main server that this computer can bring back.
        offer: Vec<LentFile>,
    },
}

#[derive(Debug, Error)]
pub enum LentCopyError {
    /// Not a file this computer may be handed now, whatever the cause.
    #[error("not available")]
    NotAvailable,
    /// Past the end, or more than [`MAX_LENT_RANGE`].
    #[error("range not satisfiable")]
    RangeNotSatisfiable,
    /// A report with more than [`MAX_LENT_REPORT`] entries, or a number no disk has.
    #[error("invalid report")]
    Invalid,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// The main server's side of a lent computer's copies. The computer always starts the exchange.
#[async_trait]
pub trait LentCopies: Send + Sync {
    /// Keeps the space report and returns what to do.
    async fn work(
        &self,
        machine: StorageMachineIdentity,
        space: LentSpace,
    ) -> Result<LentWork, LentCopyError>;

    /// Stored bytes of a file assigned to this computer. The hand-out is recorded before the first byte leaves, and
    /// takes back whatever the computer had proven about the file.
    async fn open(
        &self,
        machine_id: Uuid,
        blob_id: Uuid,
        range: ByteRange,
    ) -> Result<ByteStream, LentCopyError>;

    /// The computer holds these files whole. One this server never gave it is taken into the books, so that it is
    /// either used or erased.
    async fn held(&self, machine_id: Uuid, files: &[LentFile]) -> Result<(), LentCopyError>;

    /// These copies are damaged or missing there; they are fetched again.
    async fn lost(&self, machine_id: Uuid, blob_ids: &[Uuid]) -> Result<(), LentCopyError>;

    /// Keeps the answers; the copies count once this server has worked out the same itself.
    async fn answer(&self, machine_id: Uuid, answers: &[CopyAnswer]) -> Result<(), LentCopyError>;

    /// These copies are erased. Only copies ordered erased are struck off.
    async fn erased(&self, machine_id: Uuid, blob_ids: &[Uuid]) -> Result<(), LentCopyError>;

    /// A removed computer has erased everything: it is struck off, and its token is unknown from now on.
    async fn erased_everything(&self, machine: StorageMachineIdentity)
    -> Result<(), LentCopyError>;
}

#[derive(Debug, Error)]
pub enum EraseStopError {
    #[error("forbidden")]
    Forbidden,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Erasing after a mass deletion waits for an administrator (D69). Deleted accounts and removed computers do not wait.
#[async_trait]
pub trait LentEraseStop: Send + Sync {
    /// Since when erasing waits; `None` while it does not.
    async fn stopped_at(&self, actor: &Actor) -> Result<Option<Timestamp>, EraseStopError>;

    /// The files were meant to go: their copies are erased when their 30 days are over.
    async fn release(&self, actor: &Actor) -> Result<(), EraseStopError>;
}
