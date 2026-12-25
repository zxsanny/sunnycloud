use std::sync::Arc;

use async_trait::async_trait;
use sc_clock::Timestamp;
use uuid::Uuid;

use super::effect::CommitEffect;
use super::model::{ListingPage, LiveFileLookup, NodeView, RevisionView};
use super::publish::{PublishEntry, PublishResult, TreeCommitError};
use super::service::{TreeReaderError, TreeServiceError};
use super::watch::{FolderChanges, FolderWatch, FolderWatchError};
use crate::sharing::SharedScope;

/// The tree as a member of a share sees it (contract `user_shares.md`): only the shared item and the live items
/// below it, vaults left out. Anything else answers as a random id does. The parent of the shared item and
/// `client_meta` are always `None`.
///
/// A write needs the editor role (`Forbidden`) and a share that still stands (`NotFound`), both checked in its own
/// transaction. The shared item itself is never renamed, moved or deleted (`Forbidden`).
#[async_trait]
pub trait SharedTree: Send + Sync {
    /// The live nodes among `(owner, node)` pairs, in no order; a gone node, or one in a vault, is left out.
    async fn live_tops(&self, tops: &[(Uuid, Uuid)]) -> Result<Vec<NodeView>, TreeReaderError>;

    async fn get_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<NodeView, TreeReaderError>;

    async fn list_children(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError>;

    /// `list_children` with the folders alone, paged by the same cursor.
    async fn list_folders(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError>;

    /// The picture that a page of `folder_id` starts from. The page lists the folder after this call.
    async fn watch_folder(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
    ) -> Result<FolderWatch, FolderWatchError>;

    /// What changed in the folder since the last call, and `watch` moved on. Names nothing that is not in the folder
    /// now or was in `watch`. After an error the watch is not to be used again.
    async fn folder_changes(
        &self,
        scope: &SharedScope,
        watch: &mut FolderWatch,
    ) -> Result<FolderChanges, FolderWatchError>;

    async fn resolve_live_file(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<LiveFileLookup, TreeReaderError>;

    /// Current revisions only; a kept old one is `NotFound`.
    async fn get_revision(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<RevisionView, TreeReaderError>;

    /// The file that a save based on `revision_id`, current or old, goes to: a file below the shared folder, which
    /// may be deleted. `None` for any other revision, also of a file moved out. For a file shared on its own it is
    /// that file whatever `revision_id` names: a conflict moves the member's own revision to a copy outside the share.
    async fn file_to_save(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<Option<Uuid>, TreeReaderError>;

    async fn create_folder(
        &self,
        scope: &SharedScope,
        parent_id: Uuid,
        name: &str,
    ) -> Result<NodeView, TreeServiceError>;

    /// `VaultBoundary` for moving a folder that has a vault below it.
    async fn update_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        new_name: Option<&str>,
        new_parent: Option<Uuid>,
    ) -> Result<NodeView, TreeServiceError>;

    /// `VaultBoundary` for a folder that has a vault below it.
    async fn delete_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<(), TreeServiceError>;

    /// `TreeCommit::publish` into the owner's tree, with the member as the author of the new revisions and `label`
    /// in the names of conflict copies. An entry whose file or folder is outside the share fails as for a random
    /// id. A save brings back deleted folders below the shared item, never the item itself or a folder above it.
    /// A conflict copy of a shared single file lands beside it, outside the share.
    async fn publish(
        &self,
        scope: &SharedScope,
        label: &str,
        entries: Vec<PublishEntry>,
        effects: Vec<Arc<dyn CommitEffect>>,
        now: Timestamp,
    ) -> Result<PublishResult, TreeCommitError>;
}
