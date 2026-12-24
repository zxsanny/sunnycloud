//! The tree reads of `start_upload`, all before its transaction and none of them a write: the parent check and
//! the tree cases of the `NothingToSend` rule (`upload_service.md` § `NothingToSend` rule). The committed-key
//! case of that rule reads `upload_sessions` and runs first, in `crate::upload`.

use contracts::{
    LiveFileLookup, NodeKind, NodeSelector, NodeState, TreeReader, TreeReaderError, UploadError,
};
use sc_ids::FileHash;
use sc_names::ValidName;
use uuid::Uuid;

use crate::access::Access;

/// A live folder of the account, in the share when a member asks; `true` when it is in a vault (02's membership
/// answer, E-30/c01). A tombstoned parent, or one under a tombstoned ancestor, is not found: the port has no
/// `ParentDeleted`. It is not asked for when a member's `base_revision` names a file of the share, since the parent of
/// a shared file is outside the share: the file's own vault answer counts then (a file in a shared vault, ADR-021).
pub(crate) async fn check_parent(
    tree: &dyn TreeReader,
    access: Access<'_>,
    parent_id: Uuid,
    base_revision: Option<Uuid>,
) -> Result<bool, UploadError> {
    let found = match access {
        Access::Own(_) | Access::Link { .. } => {
            tree.get_node(access.account(), NodeSelector::Id(parent_id))
                .await
        }
        Access::Shared { scope, tree, .. } => {
            let file = match base_revision {
                Some(base) => tree.file_to_save(scope, base).await.map_err(tree_fault)?,
                None => None,
            };
            if let Some(file) = file {
                return match tree.get_node(scope, file).await {
                    Ok(node) => Ok(node.vault),
                    Err(TreeReaderError::NotFound) => Err(UploadError::ParentNotFound),
                    Err(other) => Err(tree_fault(other)),
                };
            }
            tree.get_node(scope, parent_id).await
        }
    };
    match found {
        Ok(node) if node.state == NodeState::Tombstone => Err(UploadError::ParentNotFound),
        Ok(node) if node.kind != NodeKind::Folder => Err(UploadError::NotAFolder),
        Ok(node) => Ok(node.vault),
        Err(TreeReaderError::NotFound) => Err(UploadError::ParentNotFound),
        Err(other) => Err(tree_fault(other)),
    }
}

/// The current revision that already holds `content_hash`, if any: of the node owning `base_revision` when one
/// is given, else of the live file at `(parent_id, name)` matched by `name_key`. A folder, a tombstone, another
/// hash, no node, and an unknown or foreign base all give `None` (a session starts). A member of a share is
/// answered only for a base that is the current revision of a file in the share.
pub(crate) async fn same_content(
    tree: &dyn TreeReader,
    access: Access<'_>,
    parent_id: Uuid,
    name: &ValidName,
    base_revision: Option<Uuid>,
    content_hash: &FileHash,
) -> Result<Option<Uuid>, UploadError> {
    let account = match access {
        Access::Own(account) => account,
        // Whatever the folder holds, a visitor sends the file and learns nothing (ADR-027).
        Access::Link { .. } => return Ok(None),
        Access::Shared { scope, tree, .. } => {
            let Some(base) = base_revision else {
                return Ok(None);
            };
            return match tree.get_revision(scope, base).await {
                Ok(current) => Ok((current.content_hash == *content_hash).then_some(current.id)),
                Err(TreeReaderError::NotFound) => Ok(None),
                Err(other) => Err(tree_fault(other)),
            };
        }
    };
    let node = match base_revision {
        Some(base) => match tree.get_revision(account, base).await {
            Ok(revision) => revision.node_id,
            Err(TreeReaderError::NotFound) => return Ok(None),
            Err(other) => return Err(tree_fault(other)),
        },
        None => match tree.find_live_node(account, parent_id, name.as_str()).await {
            Ok(Some(node)) if node.kind == NodeKind::File => node.id,
            Ok(_) => return Ok(None),
            Err(other) => return Err(tree_fault(other)),
        },
    };
    let file = match tree.resolve_live_file(account, node).await {
        Ok(LiveFileLookup::Found(file)) if file.kind == NodeKind::File => file,
        Ok(_) | Err(TreeReaderError::NotFound) => return Ok(None),
        Err(other) => return Err(tree_fault(other)),
    };
    Ok(file
        .revision
        .filter(|revision| revision.content_hash == *content_hash)
        .map(|revision| revision.id))
}

fn tree_fault(error: TreeReaderError) -> UploadError {
    UploadError::Unexpected(Box::new(error))
}
