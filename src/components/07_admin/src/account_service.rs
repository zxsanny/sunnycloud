use std::sync::Arc;
use std::time::Duration;

use contracts::{
    AccountAdmin, AccountService, AccountServiceError, AccountView, Principal, QuotaAdmin,
    QuotaView, TreeReader, async_trait,
};

const DAY_SECS: u64 = 86_400;
/// `audit_log_purge` keeps younger entries whatever the setting says.
const ACTIVITY_FLOOR_DAYS: u64 = 90;

/// `AccountService` of 07 (`view`, `quota_view`). Every read is keyed by the principal's own account id, so no
/// call can return another account's values.
pub struct AccountServiceImpl {
    accounts: Arc<dyn AccountAdmin>,
    quota: Arc<dyn QuotaAdmin>,
    tree: Arc<dyn TreeReader>,
    activity_kept: Duration,
}

impl AccountServiceImpl {
    /// `activity_kept` is the `audit_retention` setting; zero keeps every entry.
    pub fn new(
        accounts: Arc<dyn AccountAdmin>,
        quota: Arc<dyn QuotaAdmin>,
        tree: Arc<dyn TreeReader>,
        activity_kept: Duration,
    ) -> Self {
        AccountServiceImpl {
            accounts,
            quota,
            tree,
            activity_kept,
        }
    }

    pub fn accounts(&self) -> &Arc<dyn AccountAdmin> {
        &self.accounts
    }

    pub fn quota(&self) -> &Arc<dyn QuotaAdmin> {
        &self.quota
    }

    pub fn tree(&self) -> &Arc<dyn TreeReader> {
        &self.tree
    }
}

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> AccountServiceError {
    AccountServiceError::Unexpected(Box::new(error))
}

#[async_trait]
impl AccountService for AccountServiceImpl {
    /// The role is the principal's, as the authenticator resolved it; 01 supplies the name and identities, 07a
    /// the usage and 02 the root folder.
    async fn view(&self, principal: &Principal) -> Result<AccountView, AccountServiceError> {
        let account = principal.account_id;
        let profile = self.accounts.profile(account).await.map_err(unexpected)?;
        let quota = self.quota.view(account).await.map_err(unexpected)?;
        let root = self.tree.root_node(account).await.map_err(unexpected)?;
        Ok(AccountView {
            id: account,
            display_name: profile.display_name,
            role: principal.role,
            identities: profile.identities,
            quota,
            root_node_id: root.id,
            activity_kept_days: kept_days(self.activity_kept),
        })
    }

    async fn quota_view(&self, principal: &Principal) -> Result<QuotaView, AccountServiceError> {
        self.quota
            .view(principal.account_id)
            .await
            .map_err(unexpected)
    }
}

/// How long people are told that the activity log is kept; `None` for ever.
fn kept_days(retention: Duration) -> Option<u64> {
    match retention.as_secs().div_ceil(DAY_SECS) {
        0 => None,
        days => Some(days.max(ACTIVITY_FLOOR_DAYS)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_never_told_a_shorter_time_than_the_log_is_kept() {
        let days = |days: u64| kept_days(Duration::from_secs(days * DAY_SECS));

        assert_eq!([days(0), days(30), days(365)], [None, Some(90), Some(365)]);
    }
}
