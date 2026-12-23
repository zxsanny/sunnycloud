//! `PhoneVaultError`: what the app can tell the person, or do, about a vault call that failed. Texts are fixed, except the
//! server's upgrade message: none holds a name, a passphrase or a key.

use std::io;

use mobile_backup::BackupError;
use sync_core::SyncError;
use thiserror::Error;
use tracing::{error, warn};
use vault_core::VaultError;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
pub enum PhoneVaultError {
    #[error("not signed in")]
    NotSignedIn,
    #[error("server unreachable")]
    ServerUnreachable,
    /// `message` is the server's text for the user.
    #[error("client upgrade required: {message}")]
    UpgradeRequired { message: String },

    /// A server of a version without the vault.
    #[error("the server offers no vault")]
    NotOffered,
    /// The vault was erased for good, or is no longer shared with the person.
    #[error("no such vault")]
    NoVault,
    /// The vault may only be viewed: its owner did not let the person change it.
    #[error("the vault may only be viewed")]
    ReadOnly,
    /// The vault is locked, or was locked while the call ran.
    #[error("the vault is locked")]
    Locked,
    #[error("passphrase too short")]
    PassphraseTooShort,
    #[error("passphrase too easy to guess")]
    PassphraseTooWeak,
    #[error("the passphrase does not open the vault")]
    WrongPassphrase,
    #[error("not a complete recovery key")]
    RecoveryKeyIncomplete,
    #[error("the recovery key does not open the vault")]
    WrongRecoveryKey,
    /// Not the vault this phone opened before, or an older copy of it (owner decision D53). The passphrase was not used.
    #[error("not the vault this phone knows")]
    NotTheKnownVault,
    #[error("the vault's data on the server is damaged")]
    VaultDamaged,
    #[error("the vault was made by a newer version")]
    VaultTooNew,
    #[error("not enough memory to open the vault")]
    OutOfMemory,

    #[error("name not allowed")]
    NameNotAllowed,
    /// `limit` is in characters.
    #[error("name above {limit} characters")]
    NameTooLong { limit: u64 },
    #[error("the folder has this name already")]
    NameTaken,

    #[error("file above {limit} bytes")]
    FileTooLarge { limit: u64 },
    /// Changed on the server, or by someone without the vault's key. Nothing of it was saved.
    #[error("the file is damaged")]
    FileDamaged,
    /// The host could not read the file to add, or it changed meanwhile.
    #[error("the file could not be read")]
    FileUnreadable,
    /// The host could not write the file to save.
    #[error("the file could not be saved")]
    SaveFailed,
    #[error("the phone has no space left")]
    PhoneFull,
    /// The file or folder is no longer there.
    #[error("not found")]
    NotFound,
    /// Another device changed the file since it was listed.
    #[error("changed meanwhile")]
    ChangedMeanwhile,
    #[error("the account has no space left")]
    AccountFull,
    #[error("the server has no space left")]
    ServerFull,
    /// A reason the person cannot act on; the cause is logged.
    #[error("vault call failed")]
    Failed,
}

impl From<BackupError> for PhoneVaultError {
    fn from(error: BackupError) -> Self {
        match error {
            BackupError::NotSignedIn | BackupError::TokenRejected => Self::NotSignedIn,
            BackupError::UpgradeRequired { message } => Self::UpgradeRequired { message },
            BackupError::CheckpointUnavailable
            | BackupError::SessionStoreUnavailable
            | BackupError::RunFailed
            | BackupError::InvalidCode => Self::Failed,
            BackupError::ServerUnreachable
            | BackupError::HttpsRequired
            | BackupError::InvalidServerUrl => Self::ServerUnreachable,
        }
    }
}

impl From<SyncError> for PhoneVaultError {
    /// The session errors (`Unauthorized`, `CredentialUnavailable`) were handled where the request was sent.
    fn from(error: SyncError) -> Self {
        match error {
            SyncError::NameConflict => Self::NameTaken,
            SyncError::NotFound
            | SyncError::ParentNotFound
            | SyncError::ParentGone
            | SyncError::NotAFolder
            | SyncError::BlobUnavailable => Self::NotFound,
            SyncError::EditedSince { .. } => Self::ChangedMeanwhile,
            SyncError::QuotaExceeded => Self::AccountFull,
            SyncError::FreeSpaceFloor => Self::ServerFull,
            SyncError::UpgradeRequired { message, .. } => Self::UpgradeRequired { message },
            SyncError::Unauthorized | SyncError::CredentialUnavailable => Self::NotSignedIn,
            SyncError::HashMismatch { .. } => Self::FileDamaged,
            // The owner took the right to change the vault away since it was listed.
            SyncError::Unexpected { ref code, .. } if code == "forbidden" => Self::ReadOnly,
            SyncError::Transport(_) | SyncError::Cancelled | SyncError::RateLimited { .. } => {
                warn!(%error, "a request of the vault failed");
                Self::ServerUnreachable
            }
            other => {
                error!(error = %other, "a request of the vault was refused");
                Self::Failed
            }
        }
    }
}

/// What a failure of the core means when a vault is made or opened.
pub(crate) fn of_opening(error: VaultError) -> PhoneVaultError {
    match error {
        VaultError::TooShort => PhoneVaultError::PassphraseTooShort,
        VaultError::TooWeak => PhoneVaultError::PassphraseTooWeak,
        VaultError::TooLarge { limit } => PhoneVaultError::NameTooLong { limit },
        VaultError::RecoveryKeyInvalid => PhoneVaultError::RecoveryKeyIncomplete,
        VaultError::NotTheKnownVault | VaultError::HeaderRolledBack { .. } => {
            PhoneVaultError::NotTheKnownVault
        }
        VaultError::UnknownVersion => PhoneVaultError::VaultTooNew,
        VaultError::OutOfMemory => PhoneVaultError::OutOfMemory,
        VaultError::WrongPassphraseOrTampered => PhoneVaultError::WrongPassphrase,
        VaultError::HeaderMalformed
        | VaultError::HeaderAuthFailed
        | VaultError::KeyCommitmentMismatch
        | VaultError::ParamsOutOfBounds { .. } => PhoneVaultError::VaultDamaged,
        other => fault(other),
    }
}

pub(crate) fn of_name(error: VaultError) -> PhoneVaultError {
    match error {
        VaultError::TooLarge { limit } => PhoneVaultError::NameTooLong { limit },
        VaultError::NameRejected | VaultError::UnknownVersion => PhoneVaultError::FileDamaged,
        VaultError::Closed => PhoneVaultError::Locked,
        other => fault(other),
    }
}

pub(crate) fn of_encryption(error: VaultError) -> PhoneVaultError {
    match error {
        VaultError::TooLarge { limit } => PhoneVaultError::FileTooLarge { limit },
        // Fewer or more bytes than the file had when it was opened.
        VaultError::LengthMismatch | VaultError::ChunkSize => PhoneVaultError::FileUnreadable,
        VaultError::Closed => PhoneVaultError::Locked,
        other => fault(other),
    }
}

/// Everything the core refuses in a file comes from outside this phone.
pub(crate) fn of_decryption(error: VaultError) -> PhoneVaultError {
    match error {
        VaultError::Closed => PhoneVaultError::Locked,
        VaultError::UnknownVersion => PhoneVaultError::VaultTooNew,
        _ => PhoneVaultError::FileDamaged,
    }
}

fn fault(error: VaultError) -> PhoneVaultError {
    error!(%error, "the vault core failed");
    PhoneVaultError::Failed
}

/// A failure of the app's own working files.
pub(crate) fn of_storage(error: &io::Error) -> PhoneVaultError {
    if error.kind() == io::ErrorKind::StorageFull {
        return PhoneVaultError::PhoneFull;
    }
    error!(%error, "a working file of the vault could not be used");
    PhoneVaultError::Failed
}
