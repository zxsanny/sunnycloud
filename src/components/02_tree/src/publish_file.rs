//! The two targets of one `publish` entry: a new file, and a new revision of a file. A member of a share reaches
//! only what `Access` lets through (ADR-020).

use contracts::{EntryFailure, NodeKind, PublishOutcome, TreeCommitError, TreeServiceError};
use sc_db::{DbError, DbTx};
use sc_ids::new_id;
use sc_names::{name_key, validate_stored_name};
use uuid::Uuid;

use crate::conflict::insert_as_copy;
use crate::conflict_repo;
use crate::node_repo;
use crate::publish::{Committing, EntryError, Written};
use crate::publish_repo::{self, NewFile, NewRevisionRow};
use crate::service::PgTreeService;
use crate::vault_form::check_entry;

impl PgTreeService {
    /// `Created`, or `CreatedAsCopy` under a conflict-copy name when the name is taken: never a name conflict.
    /// The parent row is locked `FOR SHARE`, so nothing is added under a folder whose tombstone committed first,
    /// and the file copies the parent's vault as read under that lock: a vault created on the parent meanwhile
    /// (`crate::vault_root`) either saw nothing or committed first.
    pub(crate) async fn create_file(
        &self,
        tx: &mut DbTx,
        at: &Committing<'_>,
        parent_id: Uuid,
        name: &str,
    ) -> Result<Written, EntryError> {
        let (account, entry, now) = (at.account, at.entry, at.now);
        let name = validate_stored_name(name)
            .map_err(|reason| EntryError::Failed(EntryFailure::NameInvalid(reason.to_string())))?;
        at.access
            .check_parent(tx, parent_id)
            .await
            .map_err(|error| match error {
                TreeServiceError::NotFound => EntryError::Failed(EntryFailure::ParentNotFound),
                TreeServiceError::Unexpected(fault) => {
                    EntryError::Call(TreeCommitError::Unexpected(fault))
                }
                other => EntryError::Call(TreeCommitError::Unexpected(Box::new(other))),
            })?;
        let vault_id = match node_repo::lock_for_share(tx, account, parent_id).await? {
            None => return Err(EntryError::Failed(EntryFailure::ParentNotFound)),
            Some(parent) if parent.kind != NodeKind::Folder => {
                return Err(EntryError::Failed(EntryFailure::NotAFolder));
            }
            Some(parent) if parent.deleted => {
                return Err(EntryError::Failed(EntryFailure::ParentDeleted));
            }
            Some(parent) => parent.vault_id,
        };
        check_entry(vault_id, Some(&name), entry).map_err(EntryError::Failed)?;
        let key = name_key(&name);
        let file = NewFile {
            id: new_id(self.clock.as_ref()),
            account,
            parent_id,
            vault_id,
            name: name.as_str(),
            name_key: key.as_str(),
            revision_id: entry.revision.revision_id,
            now,
        };
        let outcome = if publish_repo::insert_file(tx, &file).await? {
            PublishOutcome::Created
        } else {
            insert_as_copy(tx, &file, at.naming).await?;
            PublishOutcome::CreatedAsCopy { node: file.id }
        };
        insert_revision(tx, at, file.id, vault_id.is_some()).await?;
        Ok(Written {
            outcome,
            node_id: file.id,
            revision_id: entry.revision.revision_id,
            counted: None,
            revived: Vec::new(),
            vault: vault_id.is_some(),
        })
    }

    /// `Revived` when the file or a folder above it is tombstoned (edit beats delete, whatever the base), else
    /// `NoChange` (same content as the current revision, whatever the base), `Replaced` (no base), `Updated` (base
    /// is the current revision) or `ConflictCopied` (stale base).
    pub(crate) async fn add_revision(
        &self,
        tx: &mut DbTx,
        at: &Committing<'_>,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<Written, EntryError> {
        let (account, entry, now) = (at.account, at.entry, at.now);
        let file = publish_repo::lock_file(tx, account, node_id)
            .await?
            .filter(|file| file.kind == NodeKind::File)
            .ok_or(EntryError::Failed(EntryFailure::NotFound))?;
        let ancestors = match file.parent_id {
            Some(parent) => conflict_repo::tombstoned_ancestors(tx, account, parent).await?,
            None => Vec::new(),
        };
        if !at.access.may_save(tx, node_id).await? {
            return Err(EntryError::Failed(EntryFailure::NotFound));
        }
        // After the access check: who may not see the file does not learn that it is in a vault.
        check_entry(file.vault_id, None, entry).map_err(EntryError::Failed)?;
        if file.deleted || !ancestors.is_empty() {
            return self.revive(tx, at, node_id, &file, ancestors).await;
        }
        let same_content =
            file.current_hash.as_deref() == Some(entry.revision.content_hash.as_bytes().as_slice());
        if let (true, Some(existing_revision)) = (same_content, file.current_revision_id) {
            return Ok(Written {
                outcome: PublishOutcome::NoChange { existing_revision },
                node_id,
                revision_id: existing_revision,
                counted: None,
                revived: Vec::new(),
                vault: file.vault_id.is_some(),
            });
        }
        // A live file always has a current revision; without one there is nothing a stale base could supersede.
        let outcome = match (base_revision, file.current_revision_id) {
            (Some(base), Some(current)) if base == current => PublishOutcome::Updated,
            (Some(_), Some(superseded)) => {
                return self
                    .keep_superseded(tx, at, node_id, &file, superseded)
                    .await;
            }
            (None, _) | (Some(_), None) => PublishOutcome::Replaced,
        };
        insert_revision(tx, at, node_id, file.vault_id.is_some()).await?;
        publish_repo::set_current(tx, account, node_id, entry.revision.revision_id, now).await?;
        Ok(Written {
            outcome,
            node_id,
            revision_id: entry.revision.revision_id,
            counted: file.counted().copied(),
            revived: Vec::new(),
            vault: file.vault_id.is_some(),
        })
    }
}

/// The blob ownership check (AZ-3712): `revisions.blob_id` references `blobs (id, account_id)`, so an unknown blob
/// and another account's blob fail the same foreign key in the entry's savepoint and give the same entry failure.
/// `BlobCatalog::get_ref` cannot replace it: it reads outside this transaction and answers `None` for an own blob
/// still `uploading` (no size yet), which every upload commit publishes.
pub(crate) async fn insert_revision(
    tx: &mut DbTx,
    at: &Committing<'_>,
    node: Uuid,
    vault: bool,
) -> Result<(), EntryError> {
    let revision = NewRevisionRow {
        account: at.account,
        node,
        revision: &at.entry.revision,
        author: at.access.member(),
        upload_link: at.access.upload_link(),
        vault,
        now: at.now,
    };
    publish_repo::insert_revision(tx, &revision)
        .await
        .map_err(|error| match error {
            DbError::ForeignKeyViolation => EntryError::Failed(EntryFailure::BlocklistMismatch),
            other => EntryError::from(other),
        })
}
