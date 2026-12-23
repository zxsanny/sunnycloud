//! The errors of the lent computer ports (AZ-4742). A refused join, a bad token and a computer or person that may not do
//! a thing answer the same 403 `forbidden`.

use contracts::{EraseStopError, LendingError, LentCopyError, StorageMachineAuthError};
use sc_error::{CorrelationId, DomainError, ErrorCode};

use super::{PortError, business, fault, invalid_field, not_found};

impl PortError for LendingError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::JoinRefused | Self::Forbidden => business(ErrorCode::Forbidden),
            Self::NotFound => not_found(),
            Self::InvalidName => business(ErrorCode::InvalidName),
            Self::TooMany => invalid_field("storage_machines", "too_many"),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for StorageMachineAuthError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for LentCopyError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotAvailable => business(ErrorCode::ContentUnavailable),
            Self::RangeNotSatisfiable => business(ErrorCode::RangeNotSatisfiable),
            Self::Invalid => business(ErrorCode::InvalidRequest),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for EraseStopError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}
