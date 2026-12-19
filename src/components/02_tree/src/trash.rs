//! `TreeTrash` (ADR-008): the user's own trash. A listing in the account scope, and a restore in one account-scope
//! transaction under the account advisory lock: the item locked, everything deleted with it (same `deleted_at`)
//! locked, every file's blob reinstated (04 refuses a collected one), the bytes reserved against the quota and
//! booked as used, the item placed (its folder, else the root folder `Restored`; a taken name becomes a
//! conflict-copy name), the rest revived in place, `FeedStamp::stamp` for every node last, COMMIT, notify. Any
//! refusal rolls everything back. A child a running cascade marks after the restore read the subtree stays in the
//! trash as an item of its own (its folder is live).

use std::time::Duration;

use contracts::{
    AccountGuardError, BlobRegistryError, FeedStampError, Placement, QuotaLedgerError,
    ReinstateOutcome, RestoreError, Seq, TouchedNodes, TrashError, TrashItem, TrashPage,
    TrashRestored, TreeCommitError, TreeTrash, async_trait,
};
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx, Scope};
use uuid::Uuid;

use crate::conflict::{Naming, revive_node};
use crate::conflict_repo::Tombstoned;
use crate::publish::EntryError;
use crate::restore::PgTreeRestore;
use crate::retry::run_retrying_each;
use crate::trash_repo::{self, ItemRow};

/// No device restores from the trash, so a conflict-copy name carries no device label.
const NO_DEVICE: &str = "";

impl PgTreeRestore {
    async fn restore_item(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        node_id: Uuid,
        now: Timestamp,
    ) -> Result<(TrashRestored, Seq), TrashError> {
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
            .filter(|item| is_item(item, since(now, self.retention())))
            .ok_or(TrashError::NotFound)?;
        let with = trash_repo::deleted_with(tx, account, node_id, item.deleted_at)
            .await
            .map_err(unexpected)?;
        let own = trash_repo::own_content(tx, account, node_id)
            .await
            .map_err(unexpected)?;
        let mut needed = 0_i64;
        for (blob, size) in own
            .iter()
            .chain(with.iter().filter_map(|row| row.content.as_ref()))
        {
            self.reinstate_for_trash(tx, account, *blob).await?;
            needed += size;
        }
        self.book(tx, account, needed).await?;
        let mut touched = Vec::with_capacity(with.len() + 2);
        let (parent, placement) = if item.parent_deleted {
            let (folder, created) = self
                .restored_folder(tx, account, now)
                .await
                .map_err(from_restore)?;
            if created {
                touched.push(folder);
            }
            trash_repo::reparent(tx, account, node_id, folder)
                .await
                .map_err(unexpected)?;
            (folder, Placement::Restored)
        } else {
            (item.parent_id, Placement::Original)
        };
        let naming = Naming {
            at: now,
            device_label: NO_DEVICE,
        };
        let top = Tombstoned {
            id: node_id,
            parent_id: parent,
            name: item.name.clone(),
        };
        revive_node(tx, account, &top, &naming, now)
            .await
            .map_err(entry_error)?;
        touched.push(node_id);
        let ids: Vec<Uuid> = with.iter().map(|row| row.id).collect();
        let revived = trash_repo::revive_all(tx, account, &ids, item.deleted_at, now)
            .await
            .map_err(unexpected)?;
        touched.extend(ids);
        let name = trash_repo::name(tx, account, node_id)
            .await
            .map_err(unexpected)?;
        let seq = self
            .tree
            .stamp
            .stamp(tx, account, TouchedNodes(touched))
            .await
            .map_err(|error| match error {
                FeedStampError::Unexpected(fault) => TrashError::Unexpected(fault),
                missing @ FeedStampError::AccountFeedMissing => {
                    TrashError::Unexpected(Box::new(missing))
                }
            })?;
        let restored = TrashRestored {
            node_id,
            parent_id: parent,
            name,
            placement,
            nodes: revived + 1,
        };
        Ok((restored, seq))
    }

    async fn reinstate_for_trash(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        blob: Uuid,
    ) -> Result<(), TrashError> {
        match self
            .registry()
            .reinstate_in_tx(tx, account, blob)
            .await
            .map_err(|BlobRegistryError::Unexpected(fault)| TrashError::Unexpected(fault))?
        {
            ReinstateOutcome::Reinstated => Ok(()),
            ReinstateOutcome::BeyondRetention | ReinstateOutcome::FileMissing => {
                Err(TrashError::ContentGone)
            }
        }
    }

    /// The restored bytes must fit the quota like an upload (a reservation the ledger grants or refuses), then
    /// count as used.
    async fn book(&self, tx: &mut DbTx, account: Uuid, bytes: i64) -> Result<(), TrashError> {
        if bytes == 0 {
            return Ok(());
        }
        let quota = &self.tree.quota;
        quota
            .reserve(tx, account, bytes)
            .await
            .map_err(|error| quota_error(error, bytes))?;
        quota
            .release_reservation(tx, account, bytes)
            .await
            .map_err(|error| quota_error(error, bytes))?;
        quota
            .adjust_used(tx, account, bytes)
            .await
            .map_err(|error| quota_error(error, bytes))
    }
}

#[async_trait]
impl TreeTrash for PgTreeRestore {
    async fn list_trash(
        &self,
        account: Uuid,
        after: Option<&str>,
        limit: u32,
    ) -> Result<TrashPage, TrashError> {
        let after = after.map(parse_key).transpose()?;
        let now = self.tree.clock.now_utc();
        let retention = self.retention();
        let since = since(now, retention);
        let rows = run_retrying_each(&self.tree.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                trash_repo::page(
                    tx,
                    account,
                    since,
                    micros(retention),
                    after,
                    limit.saturating_add(1),
                )
                .await
                .map_err(unexpected)
            }
        })
        .await?;
        let more = rows.len() > limit as usize;
        let items: Vec<TrashItem> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| TrashItem {
                node_id: row.id,
                parent_id: row.parent_id,
                kind: row.kind,
                name: row.name,
                size: row.size,
                deleted_at: row.deleted_at,
                restorable_until: row.restorable_until,
                vault: row.vault,
            })
            .collect();
        let next = items
            .last()
            .filter(|_| more)
            .map(|last| format!("{}_{}", last.deleted_at.as_unix_micros(), last.node_id));
        Ok(TrashPage { items, next })
    }

    async fn restore_from_trash(
        &self,
        account: Uuid,
        node_id: Uuid,
    ) -> Result<TrashRestored, TrashError> {
        let now = self.tree.clock.now_utc();
        let (restored, seq) = run_retrying_each(&self.tree.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| self.restore_item(tx, account, node_id, now).await
        })
        .await?;
        self.tree.notifier.notify(account, seq);
        Ok(restored)
    }

    async fn erase_from_trash(&self, account: Uuid, node_id: Uuid) -> Result<(), TrashError> {
        self.erase(account, node_id).await
    }

    async fn empty_trash(&self, account: Uuid) -> Result<u64, TrashError> {
        self.empty(account).await
    }
}

/// A trash item: deleted on its own (not with its folder), within the retention, and not inside a vault.
pub(crate) fn is_item(item: &ItemRow, since: Timestamp) -> bool {
    !item.with_parent && !item.in_vault && item.deleted_at >= since
}

/// The oldest deletion the retention still covers.
pub(crate) fn since(now: Timestamp, retention: Duration) -> Timestamp {
    now.checked_sub(retention)
        .unwrap_or(Timestamp::from_unix_micros(0))
}

fn micros(duration: Duration) -> i64 {
    i64::try_from(duration.as_micros()).unwrap_or(i64::MAX)
}

/// `<micros>_<node id>`, as `list_trash` issues it.
fn parse_key(key: &str) -> Result<(Timestamp, Uuid), TrashError> {
    let (micros, id) = key.split_once('_').ok_or(TrashError::InvalidCursor)?;
    let micros: i64 = micros.parse().map_err(|_| TrashError::InvalidCursor)?;
    let id = Uuid::parse_str(id).map_err(|_| TrashError::InvalidCursor)?;
    Ok((Timestamp::from_unix_micros(micros), id))
}

fn quota_error(error: QuotaLedgerError, needed: i64) -> TrashError {
    match error {
        QuotaLedgerError::QuotaExceeded { limit, used, .. } => TrashError::QuotaExceeded {
            limit,
            used,
            needed,
        },
        QuotaLedgerError::Unexpected(fault) => TrashError::Unexpected(fault),
        other => TrashError::Unexpected(Box::new(other)),
    }
}

fn from_restore(error: RestoreError) -> TrashError {
    match error {
        RestoreError::Unexpected(fault) => TrashError::Unexpected(fault),
        other => TrashError::Unexpected(Box::new(other)),
    }
}

/// The conflict helpers are shared with `publish`; their failures are all the unexpected tier here.
fn entry_error(error: EntryError) -> TrashError {
    match error {
        EntryError::Call(TreeCommitError::Unexpected(fault)) => TrashError::Unexpected(fault),
        EntryError::Call(other) => TrashError::Unexpected(Box::new(other)),
        EntryError::Failed(failure) => TrashError::Unexpected(format!("{failure:?}").into()),
    }
}

pub(crate) fn unexpected(error: DbError) -> TrashError {
    TrashError::Unexpected(Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(deleted_at: i64, with_parent: bool, in_vault: bool) -> ItemRow {
        ItemRow {
            parent_id: Uuid::nil(),
            name: "Docs".to_owned(),
            deleted_at: Timestamp::from_unix_micros(deleted_at),
            parent_deleted: false,
            with_parent,
            in_vault,
        }
    }

    #[test]
    fn only_what_was_deleted_on_its_own_outside_a_vault_and_within_the_retention_is_an_item() {
        // Arrange
        let since = Timestamp::from_unix_micros(100);
        let rows = [
            item(100, false, false),
            item(99, false, false),
            item(150, true, false),
            item(150, false, true),
        ];

        // Act
        let items = rows.map(|row| is_item(&row, since));

        // Assert
        assert_eq!(items, [true, false, false, false]);
    }

    #[test]
    fn a_page_key_round_trips_and_a_foreign_one_is_refused() {
        // Arrange
        let id = Uuid::from_u128(7);
        let key = format!("1700_{id}");

        // Act
        let parsed = parse_key(&key).expect("a key it issues");
        let foreign = ["", "x_y", "17_not-a-uuid", "1700"].map(|key| parse_key(key).is_err());

        // Assert
        assert_eq!(parsed, (Timestamp::from_unix_micros(1700), id));
        assert_eq!(foreign, [true; 4]);
    }
}
