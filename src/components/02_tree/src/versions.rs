//! `FileVersions` (ADR-026): the versions of a live file, and the restore of one. The restore is one account-scope
//! transaction under the account advisory lock: the caller admitted, the file locked, the blob reinstated, the size
//! difference booked against the quota, the file pointed at the old revision row (never a second row), the replaced
//! blob queued with a full retention, the feed stamped last. Any refusal rolls everything back.

use contracts::{
    BlobRegistryError, Due, FeedStampError, FileVersion, FileVersions, GcQueueError, GcReason,
    NodeKind, NodeState, QuotaLedgerError, ReinstateOutcome, Seq, ShareRole, TouchedNodes,
    VersionCaller, VersionError, VersionPage, async_trait,
};
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx, Scope};
use uuid::Uuid;

use crate::restore::PgTreeRestore;
use crate::retry::run_retrying_each;
use crate::shared::{Access, Refused};
use crate::{conflict_repo, node_repo, publish_repo, revision_repo, shared_repo, versions_repo};

impl PgTreeRestore {
    async fn restore_version_in(
        &self,
        tx: &mut DbTx,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
        now: Timestamp,
    ) -> Result<Option<Seq>, VersionError> {
        let account = caller.account();
        let access = match caller {
            VersionCaller::Owner(_) => Access::Own,
            VersionCaller::Member(scope) => Access::Shared {
                scope,
                guard: self.share_guard.as_ref(),
            },
        };
        self.tree
            .admit(tx, account, access)
            .await
            .map_err(refused)?;
        tx.advisory_lock_account(account)
            .await
            .map_err(unexpected)?;
        // Locked first: a delete that takes no account lock is then either seen by the check or waits for this one.
        let file = publish_repo::lock_file(tx, account, node_id)
            .await
            .map_err(unexpected)?
            .ok_or(VersionError::NotFound)?;
        require_live_file(tx, caller, node_id).await?;
        let picked = versions_repo::one(tx, account, node_id, now, revision_id)
            .await
            .map_err(unexpected)?
            .ok_or(VersionError::NotFound)?;
        let current = file.current.ok_or(VersionError::NotFound)?;
        if picked.kept_until.is_none() {
            return Ok(None);
        }
        let blob = revision_repo::revision(tx, account, revision_id)
            .await
            .map_err(unexpected)?
            .ok_or(VersionError::NotFound)?
            .blob_id;
        match self
            .registry()
            .reinstate_in_tx(tx, account, blob)
            .await
            .map_err(|BlobRegistryError::Unexpected(fault)| VersionError::Unexpected(fault))?
        {
            ReinstateOutcome::Reinstated => {}
            ReinstateOutcome::BeyondRetention | ReinstateOutcome::FileMissing => {
                return Err(VersionError::ContentGone);
            }
        }
        let delta = picked.size - current.size;
        let booked = if delta > 0 {
            self.book(tx, account, delta).await
        } else {
            self.tree.quota.adjust_used(tx, account, delta).await
        };
        booked.map_err(|error| quota_error(error, delta))?;
        publish_repo::set_current(tx, account, node_id, revision_id, now)
            .await
            .map_err(unexpected)?;
        self.tree
            .gc
            .schedule_in_tx(tx, current.blob_id, GcReason::Replaced, Due::AfterRetention)
            .await
            .map_err(|GcQueueError::Unexpected(fault)| VersionError::Unexpected(fault))?;
        self.tree
            .stamp
            .stamp(tx, account, TouchedNodes(vec![node_id]))
            .await
            .map(Some)
            .map_err(|error| match error {
                FeedStampError::Unexpected(fault) => VersionError::Unexpected(fault),
                missing @ FeedStampError::AccountFeedMissing => {
                    VersionError::Unexpected(Box::new(missing))
                }
            })
    }
}

#[async_trait]
impl FileVersions for PgTreeRestore {
    async fn list_versions(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        after: Option<&str>,
        limit: u32,
    ) -> Result<VersionPage, VersionError> {
        require_editor(caller)?;
        let after = after.map(parse_key).transpose()?;
        let account = caller.account();
        let now = self.tree.clock.now_utc();
        run_retrying_each(&self.tree.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                require_live_file(tx, caller, node_id).await?;
                let current = versions_repo::current(tx, account, node_id)
                    .await
                    .map_err(unexpected)?
                    .ok_or(VersionError::NotFound)?;
                let wanted = limit.saturating_add(1);
                let mut earlier = versions_repo::earlier(tx, account, node_id, now, after, wanted)
                    .await
                    .map_err(unexpected)?;
                let more = earlier.len() > limit as usize;
                earlier.truncate(limit as usize);
                let next = earlier.last().filter(|_| more).map(key);
                Ok(VersionPage {
                    current,
                    earlier,
                    next,
                })
            }
        })
        .await
    }

    async fn get_version(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
    ) -> Result<FileVersion, VersionError> {
        require_editor(caller)?;
        let account = caller.account();
        let now = self.tree.clock.now_utc();
        run_retrying_each(&self.tree.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                require_live_file(tx, caller, node_id).await?;
                versions_repo::one(tx, account, node_id, now, revision_id)
                    .await
                    .map_err(unexpected)?
                    .ok_or(VersionError::NotFound)
            }
        })
        .await
    }

    async fn restore_version(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), VersionError> {
        require_editor(caller)?;
        let account = caller.account();
        let now = self.tree.clock.now_utc();
        let seq = run_retrying_each(&self.tree.db, Scope::Account(account), || {
            async move |tx: &mut DbTx| {
                self.restore_version_in(tx, caller, node_id, revision_id, now)
                    .await
            }
        })
        .await?;
        if let Some(seq) = seq {
            self.tree.notifier.notify(account, seq);
        }
        Ok(())
    }
}

/// The role as it was when the scope was opened; a restore reads it again in its transaction.
fn require_editor(caller: &VersionCaller) -> Result<(), VersionError> {
    match caller {
        VersionCaller::Member(scope) if scope.role() == ShareRole::Viewer => {
            Err(VersionError::Forbidden)
        }
        _ => Ok(()),
    }
}

/// A live file below live folders, inside the share for a member.
async fn require_live_file(
    tx: &mut DbTx,
    caller: &VersionCaller,
    node_id: Uuid,
) -> Result<(), VersionError> {
    let account = caller.account();
    if let VersionCaller::Member(scope) = caller
        && !shared_repo::in_reach(tx, account, scope.top(), node_id)
            .await
            .map_err(unexpected)?
    {
        return Err(VersionError::NotFound);
    }
    let node = node_repo::view(tx, account, node_id)
        .await
        .map_err(unexpected)?
        .filter(|node| node.kind == NodeKind::File && node.state == NodeState::Live)
        .ok_or(VersionError::NotFound)?;
    let folder = node.parent_id.ok_or(VersionError::NotFound)?;
    let gone = conflict_repo::tombstoned_ancestors(tx, account, folder)
        .await
        .map_err(unexpected)?;
    if gone.is_empty() {
        Ok(())
    } else {
        Err(VersionError::NotFound)
    }
}

fn key(version: &FileVersion) -> String {
    format!(
        "{}_{}",
        version.created_at.as_unix_micros(),
        version.revision_id
    )
}

fn parse_key(key: &str) -> Result<(Timestamp, Uuid), VersionError> {
    crate::trash::split_key(key).ok_or(VersionError::InvalidCursor)
}

fn refused(refused: Refused) -> VersionError {
    match refused {
        Refused::AccountNotActive | Refused::NotFound => VersionError::NotFound,
        Refused::Forbidden => VersionError::Forbidden,
        Refused::Unexpected(fault) => VersionError::Unexpected(fault),
    }
}

fn quota_error(error: QuotaLedgerError, needed: i64) -> VersionError {
    match error {
        QuotaLedgerError::QuotaExceeded { limit, used, .. } => VersionError::QuotaExceeded {
            limit,
            used,
            needed,
        },
        QuotaLedgerError::Unexpected(fault) => VersionError::Unexpected(fault),
        other => VersionError::Unexpected(Box::new(other)),
    }
}

fn unexpected(error: DbError) -> VersionError {
    VersionError::Unexpected(Box::new(error))
}
