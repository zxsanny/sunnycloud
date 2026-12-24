//! `TreeCommit::publish`: one transaction in the order of the tree-commit contract. `AccountGuard::ensure_active`
//! first, the account advisory lock, every effect's `on_begin`, each entry in its own savepoint (node and revision
//! writes, the usage delta, the reservation release and the replaced blob's queue write
//! (`crate::publish_usage`), every effect's `on_entry`), every effect's `on_batch`, and
//! `FeedStamp::stamp` over the union of touched nodes as the last statement; COMMIT, then `FeedNotifier::notify`.
//! With nothing touched there is no stamp and no notify. The conflict outcomes (`ConflictCopied`, `CreatedAsCopy`,
//! `Revived`) are in `crate::conflict`.

use std::sync::Arc;

use contracts::{
    Begin, CommitActor, CommitEffect, EffectError, EntryFailure, EntryOutcome, EntryResult,
    FeedStampError, PublishEntry, PublishOutcome, PublishResult, PublishedEntry, Seq,
    StoredResponse, Target, TouchedNodes, TreeCommit, TreeCommitError, async_trait,
};
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx, Scope};
use sc_error::ErrorCode;
use uuid::Uuid;

use crate::conflict::Naming;
use crate::node_repo::CurrentContent;
use crate::publish_usage::usage;
use crate::retry::run_retrying_each;
use crate::service::PgTreeService;
use crate::shared::{Access, Refused};

enum Done {
    Replayed(StoredResponse),
    Published(Vec<EntryResult>, Option<Seq>),
}

/// The end of one entry: a typed failure rolls back its savepoint only; `Call` ends the whole call.
pub(crate) enum EntryError {
    Failed(EntryFailure),
    Call(TreeCommitError),
}

impl From<DbError> for EntryError {
    fn from(error: DbError) -> Self {
        EntryError::Call(TreeCommitError::Unexpected(Box::new(error)))
    }
}

/// A published entry before the effects see it: its outcome, node, revision, the revision of the file that
/// counted in usage before it (`crate::publish_usage`), the ancestors a revival brought back (touched besides
/// the outcome's own nodes) and whether the node is in a vault (its `vault_id`, read from the row the entry
/// locked: the file, or a new file's parent).
pub(crate) struct Written {
    pub outcome: PublishOutcome,
    pub node_id: Uuid,
    pub revision_id: Uuid,
    pub counted: Option<CurrentContent>,
    pub revived: Vec<Uuid>,
    pub vault: bool,
}

/// One call: the account whose tree changes, the label in conflict-copy names, who writes and the commit time.
pub(crate) struct Commit<'a> {
    pub account: Uuid,
    pub label: &'a str,
    pub access: Access<'a>,
    pub now: Timestamp,
}

/// What every step of one entry needs: the account, who writes, the entry, the inputs of conflict-copy names and the
/// commit time of the rows.
pub(crate) struct Committing<'a> {
    pub account: Uuid,
    pub access: Access<'a>,
    pub entry: &'a PublishEntry,
    pub naming: &'a Naming<'a>,
    pub now: Timestamp,
}

/// Stands for the device in the name a received file gets when its own is taken.
const UPLOAD_LINK_LABEL: &str = "upload link";

#[async_trait]
impl TreeCommit for PgTreeService {
    async fn publish(
        &self,
        actor: CommitActor,
        entries: Vec<PublishEntry>,
        effects: Vec<Arc<dyn CommitEffect>>,
        now: Timestamp,
    ) -> Result<PublishResult, TreeCommitError> {
        let commit = Commit {
            account: actor.account_id,
            label: &actor.device_label,
            access: Access::Own,
            now,
        };
        self.publish_as(&commit, &entries, &effects).await
    }

    async fn publish_received(
        &self,
        owner: Uuid,
        link_id: Uuid,
        entries: Vec<PublishEntry>,
        effects: Vec<Arc<dyn CommitEffect>>,
        now: Timestamp,
    ) -> Result<PublishResult, TreeCommitError> {
        let commit = Commit {
            account: owner,
            label: UPLOAD_LINK_LABEL,
            access: Access::Link(link_id),
            now,
        };
        self.publish_as(&commit, &entries, &effects).await
    }
}

impl PgTreeService {
    pub(crate) async fn publish_as(
        &self,
        commit: &Commit<'_>,
        entries: &[PublishEntry],
        effects: &[Arc<dyn CommitEffect>],
    ) -> Result<PublishResult, TreeCommitError> {
        let done = run_retrying_each(&self.db, Scope::Account(commit.account), || {
            async move |tx: &mut DbTx| self.publish_in(tx, commit, entries, effects).await
        })
        .await?;
        match done {
            Done::Replayed(response) => Ok(PublishResult::Replayed(response)),
            Done::Published(results, seq) => {
                if let Some(seq) = seq {
                    self.notifier.notify(commit.account, seq);
                }
                Ok(PublishResult::Published(results))
            }
        }
    }

    async fn publish_in(
        &self,
        tx: &mut DbTx,
        commit: &Commit<'_>,
        entries: &[PublishEntry],
        effects: &[Arc<dyn CommitEffect>],
    ) -> Result<Done, TreeCommitError> {
        let Commit {
            account,
            label,
            access,
            now,
        } = *commit;
        self.admit(tx, account, access)
            .await
            .map_err(Refused::commit)?;
        tx.advisory_lock_account(account)
            .await
            .map_err(|error| TreeCommitError::Unexpected(Box::new(error)))?;
        for effect in effects {
            if let Begin::Replay(response) = effect.on_begin(tx).await.map_err(call_error)? {
                return Ok(Done::Replayed(response));
            }
        }
        let naming = Naming {
            at: self.clock.now_utc(),
            device_label: label,
        };
        let mut outcomes = Vec::with_capacity(entries.len());
        let mut revived = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let at = Committing {
                account,
                access,
                entry,
                naming: &naming,
                now,
            };
            let result = match tx
                .savepoint(async |tx| self.publish_entry(tx, &at, effects).await)
                .await
            {
                Ok((result, ancestors)) => {
                    revived.extend(ancestors);
                    result
                }
                Err(EntryError::Failed(failure)) => EntryResult::Failed(failure),
                Err(EntryError::Call(error)) => return Err(error),
            };
            outcomes.push(EntryOutcome { index, result });
        }
        for effect in effects {
            effect.on_batch(tx, &outcomes).await.map_err(call_error)?;
        }
        let seq = match touched_union(&outcomes, &revived) {
            Some(touched) => Some(self.stamp.stamp(tx, account, touched).await.map_err(
                |error| match error {
                    FeedStampError::Unexpected(fault) => TreeCommitError::Unexpected(fault),
                    missing @ FeedStampError::AccountFeedMissing => {
                        TreeCommitError::Unexpected(Box::new(missing))
                    }
                },
            )?),
            None => None,
        };
        let results = outcomes.into_iter().map(|outcome| outcome.result).collect();
        Ok(Done::Published(results, seq))
    }

    /// The entry's result and the ancestors it revived.
    async fn publish_entry(
        &self,
        tx: &mut DbTx,
        at: &Committing<'_>,
        effects: &[Arc<dyn CommitEffect>],
    ) -> Result<(EntryResult, Vec<Uuid>), EntryError> {
        let (account, entry) = (at.account, at.entry);
        let written = match &entry.target {
            Target::New { parent_id, name } => self.create_file(tx, at, *parent_id, name).await?,
            Target::Existing {
                node_id,
                base_revision,
            } => self.add_revision(tx, at, *node_id, *base_revision).await?,
        };
        let usage = usage(
            &written.outcome,
            entry.revision.size,
            written.counted.as_ref(),
        );
        self.apply_usage(tx, account, entry, &usage).await?;
        let published = PublishedEntry {
            account_id: account,
            node_id: written.node_id,
            revision_id: written.revision_id,
            content_hash: entry.revision.content_hash,
            media_type: entry.revision.media_type.clone(),
            size: entry.revision.size,
            import_hint: entry.revision.import_hint,
            vault: entry.vault || written.vault,
        };
        for effect in effects {
            effect
                .on_entry(tx, &published)
                .await
                .map_err(|error| match error {
                    EffectError::Entry(code) => {
                        EntryError::Failed(EntryFailure::EffectFailed(code))
                    }
                    batch @ EffectError::Batch(_) => EntryError::Call(call_error(batch)),
                })?;
        }
        // 03 reads `conflict_copy` as the node holding the older content, or the committed node itself when that
        // node got a conflict-copy name (`commit_service.md`, G-03-3). A member who saves a file shared on its own gets
        // that file instead of the copy, which is outside the share.
        let conflict_copy = match written.outcome {
            PublishOutcome::ConflictCopied { .. } if at.access.is_top(written.node_id) => {
                Some(written.node_id)
            }
            PublishOutcome::ConflictCopied { copy_node } => Some(copy_node),
            PublishOutcome::CreatedAsCopy { node } => Some(node),
            _ => None,
        };
        let result = EntryResult::Published {
            outcome: written.outcome,
            node_id: written.node_id,
            revision_id: written.revision_id,
            conflict_copy,
        };
        Ok((result, written.revived))
    }
}

/// The nodes the call changed, each once, in entry order, then the revived ancestors; `None` when nothing was
/// touched (no stamp).
fn touched_union(outcomes: &[EntryOutcome], revived: &[Uuid]) -> Option<TouchedNodes> {
    let mut touched: Vec<Uuid> = Vec::new();
    for outcome in outcomes {
        let EntryResult::Published {
            outcome, node_id, ..
        } = &outcome.result
        else {
            continue;
        };
        let nodes = match *outcome {
            PublishOutcome::NoChange { .. } => [None, None],
            PublishOutcome::ConflictCopied { copy_node } => [Some(*node_id), Some(copy_node)],
            PublishOutcome::Created
            | PublishOutcome::Updated
            | PublishOutcome::Replaced
            | PublishOutcome::CreatedAsCopy { .. }
            | PublishOutcome::Revived => [Some(*node_id), None],
        };
        for node in nodes.into_iter().flatten() {
            if !touched.contains(&node) {
                touched.push(node);
            }
        }
    }
    for node in revived {
        if !touched.contains(node) {
            touched.push(*node);
        }
    }
    (!touched.is_empty()).then_some(TouchedNodes(touched))
}

/// An effect error that ends the whole call; a receipt effect reports a reused commit id with its code.
fn call_error(error: EffectError) -> TreeCommitError {
    match error {
        EffectError::Entry(ErrorCode::CommitIdReused)
        | EffectError::Batch(ErrorCode::CommitIdReused) => TreeCommitError::CommitIdReused,
        EffectError::Entry(code) | EffectError::Batch(code) => TreeCommitError::EffectFailed(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn published(outcome: PublishOutcome, node_id: Uuid) -> EntryOutcome {
        EntryOutcome {
            index: 0,
            result: EntryResult::Published {
                outcome,
                node_id,
                revision_id: Uuid::new_v4(),
                conflict_copy: None,
            },
        }
    }

    #[test]
    fn the_union_holds_each_touched_node_once_in_entry_order() {
        // Arrange
        let (a, b, copy) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let outcomes = [
            published(PublishOutcome::Created, a),
            published(PublishOutcome::Updated, b),
            EntryOutcome {
                index: 2,
                result: EntryResult::Failed(EntryFailure::ParentDeleted),
            },
            published(PublishOutcome::Replaced, a),
            published(PublishOutcome::ConflictCopied { copy_node: copy }, b),
        ];

        // Act
        let touched = touched_union(&outcomes, &[]);

        // Assert
        assert_eq!(touched, Some(TouchedNodes(vec![a, b, copy])));
    }

    #[test]
    fn no_change_and_failed_entries_touch_nothing() {
        // Arrange
        let node = Uuid::new_v4();
        let outcomes = [
            published(
                PublishOutcome::NoChange {
                    existing_revision: Uuid::new_v4(),
                },
                node,
            ),
            EntryOutcome {
                index: 1,
                result: EntryResult::Failed(EntryFailure::NameInvalid("empty".into())),
            },
        ];

        // Act
        let touched = touched_union(&outcomes, &[]);

        // Assert
        assert_eq!(touched, None);
    }

    #[test]
    fn revived_ancestors_join_the_union_once_after_the_entries() {
        // Arrange
        let (file, folder, upper) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let outcomes = [published(PublishOutcome::Revived, file)];

        // Act
        let touched = touched_union(&outcomes, &[upper, folder, upper]);

        // Assert
        assert_eq!(touched, Some(TouchedNodes(vec![file, upper, folder])));
    }

    #[test]
    fn a_reused_commit_id_is_its_own_whole_call_error() {
        // Arrange
        let errors = [
            EffectError::Batch(ErrorCode::CommitIdReused),
            EffectError::Batch(ErrorCode::UploadSessionGone),
        ];

        // Act
        let mapped = errors.map(call_error);

        // Assert
        assert!(matches!(mapped[0], TreeCommitError::CommitIdReused));
        assert!(matches!(
            mapped[1],
            TreeCommitError::EffectFailed(ErrorCode::UploadSessionGone)
        ));
    }
}
