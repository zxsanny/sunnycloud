//! Ports of 07a quota.

use std::collections::HashMap;

use async_trait::async_trait;
use sc_db::DbTx;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// Ledger state of one account, in bytes. `limit_bytes` is `None` when the account has no limit of its own.
/// `shared_free` is set when neither a limit of its own nor an installation default holds the account: the bytes
/// free for everybody, and `effective_limit` is then what the account uses and holds plus those bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaView {
    pub limit_bytes: Option<i64>,
    pub effective_limit: i64,
    pub used: i64,
    pub reserved: i64,
    pub shared_free: Option<i64>,
}

/// Outcome of a granted reservation: the account's reserved total after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reserved {
    pub reserved_bytes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drift {
    pub stored: i64,
    pub computed: i64,
}

#[derive(Debug, Error)]
pub enum QuotaLedgerError {
    #[error("quota exceeded")]
    QuotaExceeded {
        limit: i64,
        used: i64,
        reserved: i64,
    },
    /// `adjust_used` would make the used total negative.
    #[error("quota invariant violated")]
    InvariantViolation,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// The ledger as 02 and 03 use it, inside their own transaction. It never opens one.
#[async_trait]
pub trait QuotaLedger: Send + Sync {
    async fn reserve(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        bytes: i64,
    ) -> Result<Reserved, QuotaLedgerError>;

    /// Clamped at zero.
    async fn release_reservation(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        bytes: i64,
    ) -> Result<(), QuotaLedgerError>;

    async fn adjust_used(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        delta: i64,
    ) -> Result<(), QuotaLedgerError>;
}

/// The space people without a limit share (04 measures it, 07a reads it).
#[async_trait]
pub trait SharedSpace: Send + Sync {
    /// Bytes the blob volume can still take above its free-space floor and within this server's space limit. The space a running upload
    /// allocated at its start is already gone from it. With lent computers, also what they add (AZ-4751).
    async fn free_bytes(&self) -> Result<i64, Fault>;
}

#[derive(Debug, Error)]
pub enum QuotaAdminError {
    #[error("not found")]
    NotFound,
    /// A limit is valid from zero up to 2^53 bytes.
    #[error("invalid limit")]
    InvalidLimit,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait QuotaAdmin: Send + Sync {
    async fn view(&self, account: Uuid) -> Result<QuotaView, QuotaAdminError>;

    /// Unknown accounts are omitted.
    async fn views(&self, accounts: &[Uuid]) -> Result<HashMap<Uuid, QuotaView>, QuotaAdminError>;

    /// `None` restores the installation default, or the shared space when there is none.
    async fn set_limit(&self, account: Uuid, limit: Option<i64>) -> Result<(), QuotaAdminError>;

    /// The installation default limit in bytes, for an account with no limit of its own; `None` when such
    /// accounts share the free space.
    fn default_quota_bytes(&self) -> Option<i64>;

    /// The free space people without a limit share; `None` when an installation default is set.
    async fn shared_free_bytes(&self) -> Result<Option<i64>, QuotaAdminError>;

    /// Compares the stored usage with the numbers the caller computed; repairs it when `repair` is set.
    async fn recompute(
        &self,
        account: Uuid,
        live_bytes: i64,
        reserved_bytes: i64,
        repair: bool,
    ) -> Result<Drift, QuotaAdminError>;
}

/// The most the files of one server may take together, whoever owns them. `data_server` of `None` is the main server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceLimit {
    pub data_server: Option<Uuid>,
    pub limit_bytes: i64,
}

/// The limits, with the size of the main server's disk they are chosen against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSpace {
    /// Servers without a limit are omitted.
    pub limits: Vec<SpaceLimit>,
    pub main_disk_bytes: i64,
}

/// The space limits of the servers, provided by 04. The main server's holds from the moment it is set; a data server
/// reads its own from its copy of the database.
#[async_trait]
pub trait SpaceLimits: Send + Sync {
    /// Servers without a limit are omitted.
    async fn all(&self) -> Result<Vec<SpaceLimit>, Fault>;

    /// The size of the disk that holds the main server's files, used or not.
    async fn main_disk_bytes(&self) -> Result<i64, Fault>;

    /// `None` removes the limit. `false` when there is no such data server. A limit below what the files take now
    /// removes none of them.
    async fn set(&self, data_server: Option<Uuid>, limit: Option<i64>) -> Result<bool, Fault>;
}
