//! The data server ports' errors (AZ-4516). A refused join, a bad token and a data server that may not do a thing
//! all answer the same 403 `forbidden`, so a caller learns nothing from which one it hit. `NotEligible` (the offered
//! file is not one the main server needs repaired) is the one 412 of these routes.

use contracts::{
    CopySourceError, DataServerAuthError, EnrolmentError, KeyDeliveryError, RepairIntakeError,
    StatusBoardError,
};
use sc_error::{CorrelationId, DomainError, ErrorCode};

use super::{PortError, business, fault, not_found};

impl PortError for EnrolmentError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::JoinRefused | Self::Forbidden => business(ErrorCode::Forbidden),
            Self::NotFound => not_found(),
            Self::InvalidName => business(ErrorCode::InvalidName),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for DataServerAuthError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for CopySourceError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotAvailable => business(ErrorCode::ContentUnavailable),
            Self::RangeNotSatisfiable => business(ErrorCode::RangeNotSatisfiable),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for RepairIntakeError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotEligible => business(ErrorCode::PreconditionFailed),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for KeyDeliveryError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::NotFound => not_found(),
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}

impl PortError for StatusBoardError {
    fn into_domain(self, request_id: CorrelationId) -> DomainError {
        match self {
            Self::Forbidden => business(ErrorCode::Forbidden),
            Self::Invalid => business(ErrorCode::InvalidRequest),
            Self::Unexpected(source) => fault(source, request_id),
        }
    }
}
