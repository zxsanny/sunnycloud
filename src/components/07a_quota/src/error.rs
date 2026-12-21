use contracts::{LifecycleError, QuotaAdminError, QuotaLedgerError};
use sc_db::{DbError, RunError};
use thiserror::Error;
use uuid::Uuid;

/// The database failure behind a `Db::run` result, whether the closure or the transaction raised it.
pub fn db_error(error: RunError<DbError>) -> DbError {
    match error {
        RunError::Closure(error) | RunError::Db(error) => error,
    }
}

/// A CHECK violation on `quota` is a counter that would go negative. Every other database failure is the
/// unexpected tier: its text goes to the log through the source, never into the message.
pub fn ledger_error(error: DbError) -> QuotaLedgerError {
    match error {
        DbError::CheckViolation => QuotaLedgerError::InvariantViolation,
        other => QuotaLedgerError::Unexpected(Box::new(other)),
    }
}

/// Every database failure of the admin calls is the unexpected tier.
pub fn admin_error(error: DbError) -> QuotaAdminError {
    QuotaAdminError::Unexpected(Box::new(error))
}

pub fn lifecycle_error(error: DbError) -> LifecycleError {
    LifecycleError::Unexpected(Box::new(error))
}

/// The installation has no default limit and no shared space was wired: a bug of the composition root.
#[derive(Debug, Error)]
#[error("no default quota and no shared space")]
pub struct NoSharedSpace;

/// The source of an unexpected ledger failure that is not a database failure.
#[derive(Debug, Error)]
pub enum LedgerFault {
    /// The account lifecycle hook creates the quota row with the account, so a missing row is a bug upstream.
    #[error("quota row missing for account {account}")]
    MissingRow { account: Uuid },
}
