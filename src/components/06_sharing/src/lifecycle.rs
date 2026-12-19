//! Sharing's part of the account lifecycle (`AccountLifecycleHook`, AZ-3702). A new account has no links; the erase
//! removes the account's links, and the user shares it gave or received (AZ-4666), in bounded batches when 07's purger
//! asks. A link whose row is gone answers as missing, and while its target is a tombstone it already does.

use contracts::{
    AccountLifecycleHook, EraseProgress, ErasedNodesHook, Fault, LifecycleError, async_trait,
};
use sc_db::{Db, DbError, DbTx, RunError, Scope};
use uuid::Uuid;

use crate::{member_repo, share_repo};

/// Registered by 12 in the hook list; 07 runs it first.
#[derive(Debug, Clone)]
pub struct PgShareLifecycle {
    db: Db,
}

impl PgShareLifecycle {
    pub fn new(db: Db) -> Self {
        PgShareLifecycle { db }
    }
}

#[async_trait]
impl AccountLifecycleHook for PgShareLifecycle {
    /// A new account has no links: no statement, no I/O.
    async fn initialize(&self, _tx: &mut DbTx, _account: Uuid) -> Result<(), LifecycleError> {
        Ok(())
    }

    /// One short account-scoped transaction per call: deletes up to `limit` rows, user shares before links, and
    /// counts what is left. An account with neither, erased or unknown, reports 0 again.
    async fn erase_batch(
        &self,
        account: Uuid,
        limit: u32,
    ) -> Result<EraseProgress, LifecycleError> {
        let remaining = self
            .db
            .run(Scope::Account(account), async |tx| {
                let deleted = member_repo::delete_batch(tx, account, limit).await?;
                share_repo::delete_batch(tx, account, limit.saturating_sub(deleted)).await?;
                Ok::<_, DbError>(
                    member_repo::count(tx, account).await? + share_repo::count(tx, account).await?,
                )
            })
            .await
            .map_err(|error| match error {
                RunError::Closure(error) | RunError::Db(error) => {
                    LifecycleError::Unexpected(Box::new(error))
                }
            })?;
        let remaining = u64::try_from(remaining)
            .map_err(|error| LifecycleError::Unexpected(Box::new(error)))?;
        Ok(EraseProgress { remaining })
    }
}

/// Nodes the owner erased from the trash (ADR-008): their member shares and links end in 02's transaction.
#[async_trait]
impl ErasedNodesHook for PgShareLifecycle {
    async fn nodes_erased(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        nodes: &[Uuid],
    ) -> Result<(), Fault> {
        member_repo::end_on_nodes(tx, account, nodes)
            .await
            .map_err(|error| Box::new(error) as Fault)?;
        share_repo::delete_on_nodes(tx, account, nodes)
            .await
            .map_err(|error| Box::new(error) as Fault)
    }
}
