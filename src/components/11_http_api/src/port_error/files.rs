use contracts::{
    ChangeFeedError, CommitServiceError, DownloadError, DriveImportError, EntryError, ResyncReason,
    TrashError, TreeReaderError, TreeServiceError, UploadError, VersionError,
};
use sc_error::{
    BusinessError, BusinessParams, CorrelationId, DomainError, ErrorCode,
    ResyncReason as WireReason,
};

use super::{PortError, business, fault, invalid_field, no_wire_code, not_found, retry_after};

impl PortError for TreeServiceError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NameInvalid(_) => business(ErrorCode::InvalidName),
            Self::NameConflict => business(ErrorCode::NameConflict),
            Self::ParentDeleted => business(ErrorCode::ParentDeleted),
            Self::NotFound => not_found(),
            Self::NotAFolder => business(ErrorCode::NotAFolder),
            Self::Cycle => business(ErrorCode::Cycle),
            Self::VaultBoundary => business(ErrorCode::VaultBoundary),
            Self::VaultEntryNotEncrypted => business(ErrorCode::VaultEntryNotEncrypted),
            Self::IsRoot => business(ErrorCode::InvalidRequest),
            Self::EditedSince { current_revision } => DomainError::Business(BusinessError::new(
                ErrorCode::EditedSince,
                BusinessParams {
                    current_revision: Some(current_revision),
                    ..BusinessParams::default()
                },
            )),
            Self::InvalidCursor => business(ErrorCode::InvalidCursor),
            Self::AccountNotActive => business(ErrorCode::AccountNotActive),
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

/// Content already collected reads as gone from the trash: the same answer as an unknown item.
impl PortError for TrashError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotFound | Self::ContentGone => not_found(),
            Self::InvalidCursor => business(ErrorCode::InvalidCursor),
            Self::QuotaExceeded { .. } => business(ErrorCode::QuotaExceeded),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for VersionError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotFound | Self::ContentGone => not_found(),
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::InvalidCursor => business(ErrorCode::InvalidCursor),
            Self::QuotaExceeded { .. } => business(ErrorCode::QuotaExceeded),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for TreeReaderError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotFound => not_found(),
            Self::NotAFolder => business(ErrorCode::NotAFolder),
            Self::InvalidCursor => business(ErrorCode::InvalidCursor),
            Self::BatchTooLarge => business(ErrorCode::BatchTooLarge),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for UploadError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::InvalidName => business(ErrorCode::InvalidName),
            Self::ParentNotFound => business(ErrorCode::ParentNotFound),
            Self::NotAFolder => business(ErrorCode::NotAFolder),
            Self::SizeTooLarge => business(ErrorCode::SizeTooLarge),
            Self::VaultFileTooLarge => business(ErrorCode::VaultFileTooLarge),
            Self::VaultEntryNotEncrypted => business(ErrorCode::VaultEntryNotEncrypted),
            Self::QuotaExceeded => business(ErrorCode::QuotaExceeded),
            Self::SessionCapReached => business(ErrorCode::SessionCapExceeded),
            Self::StagedCapReached => business(ErrorCode::StagedCapReached),
            Self::FreeSpaceFloor | Self::StorageFull => business(ErrorCode::FreeSpaceFloor),
            Self::LinkFull => business(ErrorCode::UploadLinkFull),
            Self::CannotReceive => business(ErrorCode::CannotReceive),
            Self::ClientKeyMismatch => no_wire_code("UploadError::ClientKeyMismatch", request_id),
            Self::AccountNotActive => business(ErrorCode::AccountNotActive),
            Self::UploadNotFound => business(ErrorCode::UploadSessionGone),
            Self::IndexOutOfRange => invalid_field("index", "out_of_range"),
            Self::LengthMismatch => business(ErrorCode::BlockLengthMismatch),
            Self::HashMismatch => business(ErrorCode::BlockHashMismatch),
            Self::BlockConflict => business(ErrorCode::BlockConflict),
            Self::Overloaded => business(ErrorCode::Overloaded),
            Self::NotFound => not_found(),
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Storage(source) | Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for CommitServiceError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NeedBlocks(indexes) => DomainError::Business(BusinessError::new(
                ErrorCode::NeedBlocks,
                BusinessParams {
                    need_blocks: indexes,
                    ..BusinessParams::default()
                },
            )),
            Self::BlocklistMismatch => business(ErrorCode::BlocklistMismatch),
            Self::UploadNotFound => business(ErrorCode::UploadSessionGone),
            Self::InvalidName => business(ErrorCode::InvalidName),
            Self::ParentGone => business(ErrorCode::ParentDeleted),
            Self::ParentNotFound => business(ErrorCode::ParentNotFound),
            Self::NotAFolder => business(ErrorCode::NotAFolder),
            Self::VaultFileTooLarge => business(ErrorCode::VaultFileTooLarge),
            Self::VaultEntryNotEncrypted => business(ErrorCode::VaultEntryNotEncrypted),
            Self::AccountNotActive => business(ErrorCode::AccountNotActive),
            Self::BatchTooLarge => business(ErrorCode::BatchTooLarge),
            Self::CommitIdReused => business(ErrorCode::CommitIdReused),
            Self::NotFound => not_found(),
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

/// The code of one failed entry of a batch commit, for the per-entry result in the 200 body.
pub fn entry_error_code(error: &EntryError) -> ErrorCode {
    match error {
        EntryError::InvalidName => ErrorCode::InvalidName,
        EntryError::ParentGone => ErrorCode::ParentDeleted,
        EntryError::ParentNotFound => ErrorCode::ParentNotFound,
        EntryError::NotAFolder => ErrorCode::NotAFolder,
        EntryError::VaultEntryNotEncrypted => ErrorCode::VaultEntryNotEncrypted,
        EntryError::BlocklistMismatch => ErrorCode::BlocklistMismatch,
        EntryError::UploadNotFound => ErrorCode::UploadSessionGone,
        EntryError::EffectFailed(code) => *code,
    }
}

impl PortError for DownloadError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotFound => not_found(),
            Self::RangeNotSatisfiable { .. } => business(ErrorCode::RangeNotSatisfiable),
            // One code: a client that knows no reason treats both alike, and a desktop client stops on a new code.
            Self::ContentUnavailable | Self::HoldersOffline => {
                business(ErrorCode::ContentUnavailable)
            }
            Self::Storage(source) | Self::Unexpected(source) => fault(source, request_id),
        }
    }

    fn reason(&self) -> Option<&'static str> {
        matches!(self, Self::HoldersOffline).then_some("holders_offline")
    }
}

impl PortError for ChangeFeedError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::ResyncRequired { reason } => DomainError::Business(BusinessError::new(
                ErrorCode::ResyncRequired,
                BusinessParams {
                    reason: Some(match reason {
                        ResyncReason::EpochChanged => WireReason::EpochChanged,
                        ResyncReason::BelowPurgeHorizon => WireReason::BelowPurgeHorizon,
                        ResyncReason::CursorAhead => WireReason::CursorAhead,
                    }),
                    ..BusinessParams::default()
                },
            )),
            Self::Unauthenticated => business(ErrorCode::Unauthenticated),
            Self::BadCursor => business(ErrorCode::InvalidCursor),
            Self::TooManyHolds { retry_after: delay } => retry_after(ErrorCode::RateLimited, delay),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

/// The Google Drive import's runs (AZ-4723). No connection and no run are both 404 `not_found`; a target folder
/// name the tree refuses is the tree's own `invalid_name`.
impl PortError for DriveImportError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::FeatureOff => business(ErrorCode::FeatureOff),
            Self::NotConnected | Self::NoRun => not_found(),
            Self::ReconnectNeeded => business(ErrorCode::ReconnectNeeded),
            Self::ProviderUnavailable => business(ErrorCode::ServiceUnavailable),
            Self::StateConflict => business(ErrorCode::ImportStateConflict),
            Self::TargetInvalid(..) => business(ErrorCode::InvalidName),
            Self::FolderInvalid => invalid_field("parent", "malformed"),
            Self::FolderNotFound => not_found(),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}
