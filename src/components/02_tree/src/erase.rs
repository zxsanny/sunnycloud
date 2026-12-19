//! Delete forever (ADR-008 decision 5, AZ-4699). One account-scope transaction under the account advisory lock: the
//! item locked, everything deleted with it locked, every revision blob still queued made due at once, the nodes
//! marked `erased` with, for a vault root, every deleted member of the vault (no longer listed or restorable; the rows still wait for the tombstone horizon, so the feed is
//! unchanged and nothing is stamped), then every erase hook (06 ends shares, 20 removes a vault whose root this is).

use contracts::{AccountGuardError, Due, GcQueueError, GcReason, TrashError, TreeTrash};
use sc_clock::Timestamp;
use sc_db::{DbTx, Scope};
use uuid::Uuid;

use crate::restore::PgTreeRestore;
use crate::retry::run_retrying_each;
use crate::trash::{is_item, since, unexpected};
use crate::trash_repo;

/// Items erased per listing while the trash is emptied.
const EMPTY_BATCH: u32 = 100;

impl PgTreeRestore {
    pub(crate) async fn erase(&self, account: Uuid, node_id: Uuid) -> Result<(), TrashError> {
        let now = self.tree.clock.now_utc();
        let since = since(now, self.retention());
        run_retrying_each(&self.tree.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| self.erase_item(tx, account, node_id, since).await
        })
        .await
    }

    async fn erase_item(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        node_id: Uuid,
        since: Timestamp,
    ) -> Result<(), TrashError> {
        tx.advisory_lock_account(account)
            .await
            .map_err(unexpected)?;
        self.tree
            .guard
            .ensure_active(tx, account)
            .await
            .map_err(|error| match error {
                AccountGuardError::AccountNotActive => TrashError::NotFound,
                AccountGuardError::Unexpected(fault) => TrashError::Unexpected(fault),
            })?;
        let item = trash_repo::lock_item(tx, account, node_id)
            .await
            .map_err(unexpected)?
            .filter(|item| is_item(item, since))
            .ok_or(TrashError::NotFound)?;
        let mut nodes: Vec<Uuid> = trash_repo::deleted_with(tx, account, node_id, item.deleted_at)
            .await
            .map_err(unexpected)?
            .into_iter()
            .map(|row| row.id)
            .collect();
        nodes.push(node_id);
        // An item in a vault is its root (`is_item`): every deleted member of the vault goes with it.
        for member in trash_repo::vault_deleted(tx, account, node_id)
            .await
            .map_err(unexpected)?
        {
            if !nodes.contains(&member) {
                nodes.push(member);
            }
        }
        for blob in trash_repo::queued_blobs(tx, account, &nodes)
            .await
            .map_err(unexpected)?
        {
            self.tree
                .gc
                .schedule_in_tx(tx, blob, GcReason::Deleted, Due::Now)
                .await
                .map_err(|GcQueueError::Unexpected(fault)| TrashError::Unexpected(fault))?;
        }
        trash_repo::mark_erased(tx, account, &nodes)
            .await
            .map_err(unexpected)?;
        for hook in &self.erase_hooks {
            hook.nodes_erased(tx, account, &nodes)
                .await
                .map_err(TrashError::Unexpected)?;
        }
        Ok(())
    }

    /// Erases page after page, each item in its own transaction. An item gone meanwhile (restored or erased by
    /// another request) is skipped; a page that erased nothing ends the run, so it always ends.
    pub(crate) async fn empty(&self, account: Uuid) -> Result<u64, TrashError> {
        let mut erased = 0;
        loop {
            let page = self.list_trash(account, None, EMPTY_BATCH).await?;
            let mut this_page = 0;
            for item in &page.items {
                match self.erase(account, item.node_id).await {
                    Ok(()) => this_page += 1,
                    Err(TrashError::NotFound) => {}
                    Err(other) => return Err(other),
                }
            }
            erased += this_page;
            if page.next.is_none() || this_page == 0 {
                return Ok(erased);
            }
        }
    }
}
