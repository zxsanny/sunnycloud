//! `BackupError`: the typed failures of `BackupCore` (`backup_core.md` § Types). Texts are fixed, except the server's
//! upgrade message; no token is ever part of an error.

use sync_core::SyncError;
use thiserror::Error;
use tracing::{error, warn};

use crate::outcome::RunError;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
pub enum BackupError {
    #[error("not signed in")]
    NotSignedIn,
    #[error("server unreachable")]
    ServerUnreachable,
    /// `message` is the server's text for the user.
    #[error("client upgrade required: {message}")]
    UpgradeRequired { message: String },
    #[error("token rejected")]
    TokenRejected,
    #[error("invalid code")]
    InvalidCode,
    #[error("https required")]
    HttpsRequired,
    /// The address is not an absolute `https` URL with a host (backup_core.md 1.1.0).
    #[error("invalid server url")]
    InvalidServerUrl,
    /// The checkpoint database could not be read (backup_core.md 1.1.0); the cause is logged.
    #[error("checkpoint unavailable")]
    CheckpointUnavailable,
    /// The host's credential store could not be read or written (E-27/c08); nobody is signed out for it.
    #[error("session store unavailable")]
    SessionStoreUnavailable,
    /// The run ended early for a reason the host cannot act on; the cause is logged and the next run continues.
    #[error("backup run failed")]
    RunFailed,
}

impl BackupError {
    /// The typed error of a request. Failures the host cannot act on differently read as unreachable and are logged.
    pub(crate) fn of_request(error: SyncError) -> Self {
        match error {
            SyncError::InvalidCode => Self::InvalidCode,
            SyncError::Unauthorized => Self::TokenRejected,
            SyncError::CredentialUnavailable => Self::NotSignedIn,
            SyncError::UpgradeRequired { message, .. } => Self::UpgradeRequired { message },
            other => {
                warn!(error = %other, "a request of the session failed");
                Self::ServerUnreachable
            }
        }
    }

    pub(crate) fn of_run(error: RunError) -> Self {
        match error {
            RunError::Sync(error) => Self::of_request(error),
            RunError::Checkpoint(_) | RunError::Store(_) => {
                error!(%error, "the checkpoint failed during a run");
                Self::CheckpointUnavailable
            }
            RunError::Source(_) | RunError::Folder => {
                error!(%error, "the run ended early");
                Self::RunFailed
            }
        }
    }
}
