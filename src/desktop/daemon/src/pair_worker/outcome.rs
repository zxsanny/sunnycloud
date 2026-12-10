use std::time::Duration;

use sync_core::{BatchRunError, SyncError};

use crate::delete_guard::GuardError;
use crate::local_index::{IndexError, Problem};
use crate::platform_fs::FsError;

/// Ends a pass; everything it did not finish is tried again after a wait.
#[derive(Debug, thiserror::Error)]
pub enum Stop {
    #[error(transparent)]
    Server(#[from] SyncError),
    #[error(transparent)]
    Batch(#[from] BatchRunError),
    #[error(transparent)]
    Index(#[from] IndexError),
    #[error(transparent)]
    Fs(#[from] FsError),
    #[error(transparent)]
    Guard(#[from] GuardError),
    #[error("the resume state cannot be read or written")]
    Store(#[from] sync_core::StoreError),
    #[error("the pair is gone")]
    NoPair,
    #[error("the pass ended in a panic")]
    Panicked(#[from] tokio::task::JoinError),
}

impl Stop {
    /// The wait the server asked for.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Server(SyncError::RateLimited { retry_after })
            | Self::Batch(BatchRunError::Sync(SyncError::RateLimited { retry_after })) => {
                *retry_after
            }
            _ => None,
        }
    }
}

/// What a failed call means for the one file it was about.
pub(super) enum Refusal {
    /// The server will not take it as it is.
    Final(Problem),
    /// The file changed or went away while it was read: its next hint brings it back.
    Moved,
}

/// `Err` when the failure is not about this file, so the rest of the pass would fail too.
pub(super) fn refusal(error: SyncError) -> Result<Refusal, Stop> {
    Ok(Refusal::Final(match error {
        SyncError::SourceChanged | SyncError::Io { .. } => return Ok(Refusal::Moved),
        SyncError::QuotaExceeded | SyncError::FreeSpaceFloor => Problem::QuotaExceeded,
        SyncError::SizeTooLarge => Problem::SizeTooLarge,
        SyncError::SessionCapReached => Problem::SessionCapReached,
        SyncError::NameConflict => Problem::NameConflict,
        SyncError::InvalidName => Problem::InvalidName,
        SyncError::ParentGone | SyncError::ParentNotFound | SyncError::NotAFolder => {
            Problem::ParentGone
        }
        SyncError::Cycle | SyncError::NotFound | SyncError::BlocklistMismatch => Problem::Refused,
        other => return Err(other.into()),
    }))
}

/// The same for an entry of a batch, which carries the wire code.
pub(super) fn batch_problem(code: &str) -> Problem {
    match code {
        "quota_exceeded" | "free_space_floor" => Problem::QuotaExceeded,
        "size_too_large" | "vault_file_too_large" => Problem::SizeTooLarge,
        "name_conflict" => Problem::NameConflict,
        "invalid_name" => Problem::InvalidName,
        "parent_deleted" | "parent_not_found" | "not_a_folder" => Problem::ParentGone,
        _ => Problem::Refused,
    }
}
