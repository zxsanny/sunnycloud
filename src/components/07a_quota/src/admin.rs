use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use contracts::{
    AccountLifecycleHook, Drift, EraseProgress, LifecycleError, QuotaAdmin, QuotaAdminError,
    QuotaView, SharedSpace, async_trait,
};
use sc_db::{Db, DbTx, Scope};
use sc_observability::{log_info, log_warn};
use uuid::Uuid;

use crate::admin_repo::{self, Row};
use crate::config::{MAX_LIMIT_BYTES, QuotaConfig};
use crate::error::{NoSharedSpace, admin_error, db_error, lifecycle_error};

/// Drift of both counters of one account: `stored` is the value in the row, `computed` the one the caller supplied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterDrift {
    pub used: Drift,
    pub reserved: Drift,
}

impl CounterDrift {
    pub fn found(&self) -> bool {
        self.used.stored != self.used.computed || self.reserved.stored != self.reserved.computed
    }
}

/// The admin calls and the lifecycle hook over the `quota` table. The admin calls open their own short
/// transaction; `initialize` runs in the caller's.
#[derive(Clone)]
pub struct PgQuotaAdmin {
    db: Db,
    default_quota_bytes: Option<i64>,
    sign_up_quota_bytes: i64,
    space: Option<Arc<dyn SharedSpace>>,
}

impl fmt::Debug for PgQuotaAdmin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PgQuotaAdmin")
            .field("default_quota_bytes", &self.default_quota_bytes)
            .field("sign_up_quota_bytes", &self.sign_up_quota_bytes)
            .finish_non_exhaustive()
    }
}

/// The view of a row. `shared_free` is read only for an account that no limit holds.
fn quota_view(row: Row, default_limit: Option<i64>, shared_free: Option<i64>) -> QuotaView {
    let limit = row.limit.or(default_limit);
    let shared_free = if limit.is_none() { shared_free } else { None };
    QuotaView {
        limit_bytes: row.limit,
        effective_limit: limit.unwrap_or_else(|| {
            row.used
                .saturating_add(row.reserved)
                .saturating_add(shared_free.unwrap_or(0))
        }),
        used: row.used,
        reserved: row.reserved,
        shared_free,
    }
}

impl PgQuotaAdmin {
    pub fn new(db: Db, config: QuotaConfig) -> Self {
        PgQuotaAdmin {
            db,
            default_quota_bytes: config.default_quota_bytes,
            sign_up_quota_bytes: config.sign_up_quota_bytes,
            space: None,
        }
    }

    /// The space shared by people without a limit. Required when the installation has no default limit: without it
    /// the views of such accounts fail.
    pub fn with_shared_space(mut self, space: Arc<dyn SharedSpace>) -> Self {
        self.space = Some(space);
        self
    }

    /// Measured now; `None` when an installation default is set.
    pub async fn shared_free_bytes(&self) -> Result<Option<i64>, QuotaAdminError> {
        if self.default_quota_bytes.is_some() {
            return Ok(None);
        }
        let space = self
            .space
            .as_ref()
            .ok_or_else(|| QuotaAdminError::Unexpected(Box::new(NoSharedSpace)))?;
        space
            .free_bytes()
            .await
            .map(Some)
            .map_err(QuotaAdminError::Unexpected)
    }

    pub async fn view(&self, account: Uuid) -> Result<QuotaView, QuotaAdminError> {
        let row = self
            .db
            .run(Scope::Account(account), async |tx| {
                admin_repo::view(tx, account).await
            })
            .await
            .map_err(|error| admin_error(db_error(error)))?
            .ok_or(QuotaAdminError::NotFound)?;
        let shared_free = match row.limit {
            Some(_) => None,
            None => self.shared_free_bytes().await?,
        };
        Ok(quota_view(row, self.default_quota_bytes, shared_free))
    }

    /// Unknown ids are omitted.
    pub async fn views(
        &self,
        accounts: &[Uuid],
    ) -> Result<HashMap<Uuid, QuotaView>, QuotaAdminError> {
        let rows = admin_repo::views(&self.db, accounts)
            .await
            .map_err(|error| admin_error(db_error(error)))?;
        let shared_free = if rows.iter().any(|(_, row)| row.limit.is_none()) {
            self.shared_free_bytes().await?
        } else {
            None
        };
        Ok(rows
            .into_iter()
            .map(|(account, row)| {
                (
                    account,
                    quota_view(row, self.default_quota_bytes, shared_free),
                )
            })
            .collect())
    }

    /// `None` restores the installation default or the shared space. A limit below the current use is accepted.
    pub async fn set_limit(
        &self,
        account: Uuid,
        limit: Option<i64>,
    ) -> Result<(), QuotaAdminError> {
        if limit.is_some_and(|bytes| !(0..=MAX_LIMIT_BYTES).contains(&bytes)) {
            return Err(QuotaAdminError::InvalidLimit);
        }
        let found = self
            .db
            .run(Scope::Account(account), async |tx| {
                admin_repo::set_limit(tx, account, limit).await
            })
            .await
            .map_err(|error| admin_error(db_error(error)))?;
        if !found {
            return Err(QuotaAdminError::NotFound);
        }
        log_info!("quota limit changed", account_id = account);
        Ok(())
    }

    /// Both counters against the supplied truth, for the doctor; `QuotaAdmin::recompute` returns only the
    /// `used_bytes` column of this. One WARN with the account id per call that finds drift, whether or not it is
    /// repaired. A negative supplied value cannot be stored: with `repair` it fails as an unexpected database
    /// failure, without `repair` it is reported as drift.
    pub async fn recompute_columns(
        &self,
        account: Uuid,
        live_bytes: i64,
        reserved_bytes: i64,
        repair: bool,
    ) -> Result<CounterDrift, QuotaAdminError> {
        let (used, reserved) =
            admin_repo::recompute(&self.db, account, live_bytes, reserved_bytes, repair)
                .await
                .map_err(|error| admin_error(db_error(error)))?
                .ok_or(QuotaAdminError::NotFound)?;
        let drift = CounterDrift {
            used: Drift {
                stored: used,
                computed: live_bytes,
            },
            reserved: Drift {
                stored: reserved,
                computed: reserved_bytes,
            },
        };
        if drift.found() {
            log_warn!("quota drift found", account_id = account);
        }
        Ok(drift)
    }
}

#[async_trait]
impl QuotaAdmin for PgQuotaAdmin {
    async fn view(&self, account: Uuid) -> Result<QuotaView, QuotaAdminError> {
        PgQuotaAdmin::view(self, account).await
    }

    async fn views(&self, accounts: &[Uuid]) -> Result<HashMap<Uuid, QuotaView>, QuotaAdminError> {
        PgQuotaAdmin::views(self, accounts).await
    }

    async fn set_limit(&self, account: Uuid, limit: Option<i64>) -> Result<(), QuotaAdminError> {
        PgQuotaAdmin::set_limit(self, account, limit).await
    }

    fn default_quota_bytes(&self) -> Option<i64> {
        self.default_quota_bytes
    }

    async fn shared_free_bytes(&self) -> Result<Option<i64>, QuotaAdminError> {
        PgQuotaAdmin::shared_free_bytes(self).await
    }

    fn space_limit_bytes(&self) -> Option<i64> {
        self.space.as_ref()?.limit_bytes()
    }

    /// The `used_bytes` column. `recompute_columns` reports both columns.
    async fn recompute(
        &self,
        account: Uuid,
        live_bytes: i64,
        reserved_bytes: i64,
        repair: bool,
    ) -> Result<Drift, QuotaAdminError> {
        Ok(self
            .recompute_columns(account, live_bytes, reserved_bytes, repair)
            .await?
            .used)
    }
}

#[async_trait]
impl AccountLifecycleHook for PgQuotaAdmin {
    async fn initialize(&self, tx: &mut DbTx, account: Uuid) -> Result<(), LifecycleError> {
        admin_repo::insert(tx, account)
            .await
            .map_err(lifecycle_error)
    }

    /// The account's own limit is the sign-up quota, so a later change of `default_quota` does not raise it.
    async fn initialize_signed_up(
        &self,
        tx: &mut DbTx,
        account: Uuid,
    ) -> Result<(), LifecycleError> {
        admin_repo::insert(tx, account)
            .await
            .map_err(lifecycle_error)?;
        admin_repo::set_limit(tx, account, Some(self.sign_up_quota_bytes))
            .await
            .map(drop)
            .map_err(lifecycle_error)
    }

    async fn erase_batch(
        &self,
        account: Uuid,
        _limit: u32,
    ) -> Result<EraseProgress, LifecycleError> {
        self.db
            .run(Scope::Account(account), async |tx| {
                admin_repo::delete(tx, account).await
            })
            .await
            .map_err(|error| lifecycle_error(db_error(error)))?;
        Ok(EraseProgress { remaining: 0 })
    }
}
