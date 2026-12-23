//! Folder create, rename, move and delete. Each call is one short transaction: `AccountGuard::ensure_active`
//! first, the node writes, `FeedStamp::stamp` last, COMMIT, then `FeedNotifier::notify`. A failure rolls back
//! and consumes no `seq`. Of these only a move takes the account advisory lock; `publish` (`crate::publish`) takes
//! it too, and so does every change a member makes through a share (`crate::shared`).

use std::sync::Arc;

use contracts::{
    AccountGuard, Due, FeedNotifier, FeedStamp, FeedStampError, GcQueue, GcQueueError, GcReason,
    NodeKind, NodeState, NodeView, QuotaLedger, QuotaLedgerError, Seq, ThumbState, TouchedNodes,
    TreeServiceError,
};
use sc_clock::Clock;
use sc_db::{Db, DbError, DbTx, Scope};
use sc_ids::new_id;
use sc_names::{ValidName, name_key, validate_stored_name};
use uuid::Uuid;

use crate::node_repo::{self, CurrentContent, NewFolder, NodeChange, NodeRow};
use crate::retry::run_retrying_each;
use crate::shared::{Access, Refused};
use crate::vault_form::check_name;

/// The unique index that keeps names unique per folder by `name_key`; it is the arbiter of a name conflict.
const NAME_INDEX: &str = "nodes_parent_name_key";

/// The tree mutations of `TreeService` and the `TreeCommit` port. The `TreeService` port, with the path and device
/// queries, is in `crate::service_queries`.
pub struct PgTreeService {
    pub(crate) db: Db,
    pub(crate) guard: Arc<dyn AccountGuard>,
    pub(crate) quota: Arc<dyn QuotaLedger>,
    pub(crate) gc: Arc<dyn GcQueue>,
    pub(crate) stamp: Arc<dyn FeedStamp>,
    pub(crate) notifier: Arc<dyn FeedNotifier>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl PgTreeService {
    pub fn new(
        db: Db,
        guard: Arc<dyn AccountGuard>,
        quota: Arc<dyn QuotaLedger>,
        gc: Arc<dyn GcQueue>,
        stamp: Arc<dyn FeedStamp>,
        notifier: Arc<dyn FeedNotifier>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        PgTreeService {
            db,
            guard,
            quota,
            gc,
            stamp,
            notifier,
            clock,
        }
    }

    pub async fn create_folder(
        &self,
        account: Uuid,
        parent_id: Uuid,
        name: &str,
    ) -> Result<NodeView, TreeServiceError> {
        self.create_folder_as(account, Access::Own, parent_id, name)
            .await
    }

    pub(crate) async fn create_folder_as(
        &self,
        account: Uuid,
        access: Access<'_>,
        parent_id: Uuid,
        name: &str,
    ) -> Result<NodeView, TreeServiceError> {
        let name = valid(name)?;
        let key = name_key(&name);
        let (name, key) = (&name, &key);
        let view = run_retrying_each(&self.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                self.admit(tx, account, access)
                    .await
                    .map_err(Refused::change)?;
                access.check_parent(tx, parent_id).await?;
                let parent = node_repo::lock_for_share(tx, account, parent_id)
                    .await
                    .map_err(unexpected)?;
                let vault_id = usable_parent(parent)?;
                check_name(vault_id, name)?;
                let now = self.clock.now_utc();
                let id = new_id(self.clock.as_ref());
                let folder = NewFolder {
                    id,
                    account,
                    parent_id,
                    vault_id,
                    name: name.as_str(),
                    name_key: key.as_str(),
                    now,
                };
                node_repo::insert_folder(tx, &folder)
                    .await
                    .map_err(name_conflict)?;
                let seq = self.stamp(tx, account, id).await?;
                Ok(NodeView {
                    id,
                    parent_id: Some(parent_id),
                    kind: NodeKind::Folder,
                    name: name.as_str().to_owned(),
                    state: NodeState::Live,
                    current_revision_id: None,
                    size: None,
                    content_hash: None,
                    media_type: None,
                    client_mtime: None,
                    created_at: now,
                    updated_at: now,
                    seq,
                    thumb_state: ThumbState::None,
                    vault: vault_id.is_some(),
                })
            }
        })
        .await?;
        self.notifier.notify(account, view.seq);
        Ok(view)
    }

    /// Rename, move, or both. A case-only rename keeps the node id; a move is refused when it would put the node
    /// under itself or across a vault boundary (`check_vault`). With no move and no new spelling (no name, or the exact stored name) the node is returned
    /// as it is: no write, no stamp, no notify.
    pub async fn update_node(
        &self,
        account: Uuid,
        node_id: Uuid,
        new_name: Option<&str>,
        new_parent: Option<Uuid>,
    ) -> Result<NodeView, TreeServiceError> {
        self.update_node_as(account, Access::Own, node_id, new_name, new_parent)
            .await
    }

    pub(crate) async fn update_node_as(
        &self,
        account: Uuid,
        access: Access<'_>,
        node_id: Uuid,
        new_name: Option<&str>,
        new_parent: Option<Uuid>,
    ) -> Result<NodeView, TreeServiceError> {
        let new_name = new_name.map(valid).transpose()?;
        let new_key = new_name.as_ref().map(name_key);
        let (new_name, new_key) = (&new_name, &new_key);
        let (view, stamped) = run_retrying_each(&self.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                self.admit(tx, account, access)
                    .await
                    .map_err(Refused::change)?;
                access
                    .check_changed(tx, node_id, new_parent.is_some())
                    .await?;
                if let Some(target) = new_parent {
                    access.check_parent(tx, target).await?;
                }
                if new_parent.is_none() {
                    let current = node_repo::view(tx, account, node_id)
                        .await
                        .map_err(unexpected)?
                        .filter(|view| view.state == NodeState::Live)
                        .ok_or(TreeServiceError::NotFound)?;
                    if current.parent_id.is_none() {
                        return Err(TreeServiceError::IsRoot);
                    }
                    if new_name
                        .as_ref()
                        .is_none_or(|name| name.as_str() == current.name)
                    {
                        return Ok((current, false));
                    }
                }
                if new_parent.is_some() {
                    tx.advisory_lock_account(account)
                        .await
                        .map_err(unexpected)?;
                }
                let node = node_repo::lock_for_update(tx, account, node_id)
                    .await
                    .map_err(unexpected)?
                    .filter(|node| !node.deleted)
                    .ok_or(TreeServiceError::NotFound)?;
                let Some(current_parent) = node.parent_id else {
                    return Err(TreeServiceError::IsRoot);
                };
                let parent_id = match new_parent {
                    Some(target) => {
                        let target_vault = check_move(tx, account, node_id, target).await?;
                        check_vault(tx, account, &node, current_parent, target_vault).await?;
                        target
                    }
                    None => current_parent,
                };
                // The parent's vault, not the node's: the vault root keeps a name everybody can read.
                if let Some(name) = new_name {
                    let vault = match node.vault_id {
                        Some(_) => node_repo::vault_of(tx, account, parent_id)
                            .await
                            .map_err(unexpected)?,
                        None => None,
                    };
                    check_name(vault, name)?;
                }
                let change = NodeChange {
                    id: node_id,
                    account,
                    parent_id,
                    name: new_name.as_ref().map(ValidName::as_str),
                    name_key: new_key.as_ref().map(|key| key.as_str()),
                    now: self.clock.now_utc(),
                };
                node_repo::update(tx, &change)
                    .await
                    .map_err(name_conflict)?;
                let mut view = node_repo::view(tx, account, node_id)
                    .await
                    .map_err(unexpected)?
                    .ok_or_else(|| unexpected(DbError::Other("updated node not found".into())))?;
                view.seq = self.stamp(tx, account, node_id).await?;
                Ok((view, true))
            }
        })
        .await?;
        if stamped {
            self.notifier.notify(account, view.seq);
        }
        Ok(view)
    }

    /// Idempotent: a tombstoned node succeeds with no change and no stamp. A file whose current revision is not
    /// `base_revision` is refused with that revision. A file's current size leaves usage and its blob is queued
    /// `deleted` after retention, in the transaction of its tombstone. A folder gets one tombstone and
    /// `cascade_pending`; its descendants are marked, and their usage released, later by the cascade.
    pub async fn delete_node(
        &self,
        account: Uuid,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<(), TreeServiceError> {
        self.delete_node_as(account, Access::Own, node_id, base_revision)
            .await
    }

    pub(crate) async fn delete_node_as(
        &self,
        account: Uuid,
        access: Access<'_>,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<(), TreeServiceError> {
        let stamped = run_retrying_each(&self.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                self.admit(tx, account, access)
                    .await
                    .map_err(Refused::change)?;
                access.check_changed(tx, node_id, true).await?;
                let node = node_repo::lock_for_update(tx, account, node_id)
                    .await
                    .map_err(unexpected)?
                    .ok_or(TreeServiceError::NotFound)?;
                if node.parent_id.is_none() {
                    return Err(TreeServiceError::IsRoot);
                }
                if node.deleted {
                    return Ok(None);
                }
                check_base(&node, base_revision)?;
                node_repo::tombstone(tx, account, node_id, self.clock.now_utc())
                    .await
                    .map_err(unexpected)?;
                if let Some(current) = node.current.filter(|_| node.kind == NodeKind::File) {
                    self.release_file(tx, account, current).await?;
                }
                self.stamp(tx, account, node_id).await.map(Some)
            }
        })
        .await?;
        if let Some(seq) = stamped {
            self.notifier.notify(account, seq);
        }
        Ok(())
    }

    /// A deleted file's current size leaves usage and its blob is queued `deleted` (AZ-3711).
    async fn release_file(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        current: CurrentContent,
    ) -> Result<(), TreeServiceError> {
        if current.size != 0 {
            self.quota
                .adjust_used(tx, account, -current.size)
                .await
                .map_err(|error| match error {
                    QuotaLedgerError::Unexpected(fault) => TreeServiceError::Unexpected(fault),
                    other => TreeServiceError::Unexpected(Box::new(other)),
                })?;
        }
        self.gc
            .schedule_in_tx(tx, current.blob_id, GcReason::Deleted, Due::AfterRetention)
            .await
            .map_err(|GcQueueError::Unexpected(fault)| TreeServiceError::Unexpected(fault))
    }

    async fn stamp(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        node: Uuid,
    ) -> Result<Seq, TreeServiceError> {
        self.stamp
            .stamp(tx, account, TouchedNodes(vec![node]))
            .await
            .map_err(|error| match error {
                FeedStampError::Unexpected(fault) => TreeServiceError::Unexpected(fault),
                missing @ FeedStampError::AccountFeedMissing => {
                    TreeServiceError::Unexpected(Box::new(missing))
                }
            })
    }
}

/// The target folder is locked like a create's parent, then the chain above it is walked for the moved node.
/// Returns the target's vault.
async fn check_move(
    tx: &mut DbTx,
    account: Uuid,
    node_id: Uuid,
    target: Uuid,
) -> Result<Option<Uuid>, TreeServiceError> {
    if target == node_id {
        return Err(TreeServiceError::Cycle);
    }
    let parent = node_repo::lock_for_share(tx, account, target)
        .await
        .map_err(unexpected)?;
    let vault = usable_parent(parent)?;
    if node_repo::reaches(tx, account, target, node_id)
        .await
        .map_err(unexpected)?
    {
        return Err(TreeServiceError::Cycle);
    }
    Ok(vault)
}

/// The move rule of E-30/c01: the server cannot encrypt or decrypt, so a node moves only to a folder of its own
/// vault membership or of the folder it leaves. Inside one vault both are that vault, and outside every vault
/// both are none; a vault root (in its vault, under a folder in none) moves between folders outside every vault.
/// Into, out of or between vaults is `VaultBoundary`. Nothing of the node changes but its parent and name, so
/// its revisions, `client_meta` and blobs stay as they are (AC-60).
async fn check_vault(
    tx: &mut DbTx,
    account: Uuid,
    node: &NodeRow,
    current_parent: Uuid,
    target_vault: Option<Uuid>,
) -> Result<(), TreeServiceError> {
    if target_vault == node.vault_id {
        return Ok(());
    }
    let left = node_repo::vault_of(tx, account, current_parent)
        .await
        .map_err(unexpected)?;
    if target_vault == left {
        Ok(())
    } else {
        Err(TreeServiceError::VaultBoundary)
    }
}

fn check_base(node: &NodeRow, base_revision: Option<Uuid>) -> Result<(), TreeServiceError> {
    match (node.kind, base_revision, node.current_revision_id) {
        (NodeKind::File, Some(base), Some(current)) if base != current => {
            Err(TreeServiceError::EditedSince {
                current_revision: current,
            })
        }
        _ => Ok(()),
    }
}

/// The parent's vault when the parent is a live folder.
fn usable_parent(parent: Option<NodeRow>) -> Result<Option<Uuid>, TreeServiceError> {
    match parent {
        None => Err(TreeServiceError::NotFound),
        Some(parent) if parent.kind != NodeKind::Folder => Err(TreeServiceError::NotAFolder),
        Some(parent) if parent.deleted => Err(TreeServiceError::ParentDeleted),
        Some(parent) => Ok(parent.vault_id),
    }
}

/// The caller asks `check_name` once it knows the vault.
fn valid(name: &str) -> Result<ValidName, TreeServiceError> {
    validate_stored_name(name).map_err(|reason| TreeServiceError::NameInvalid(reason.to_string()))
}

fn name_conflict(error: DbError) -> TreeServiceError {
    match error {
        DbError::UniqueViolation {
            constraint: Some(ref constraint),
        } if constraint == NAME_INDEX => TreeServiceError::NameConflict,
        other => unexpected(other),
    }
}

pub(crate) fn unexpected(error: DbError) -> TreeServiceError {
    TreeServiceError::Unexpected(Box::new(error))
}
