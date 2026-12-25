//! The per-account fake of 02's tree for a member of a share. Its caller is the member of the scope, so in the matrix
//! an id that is not the member's own lies outside the share.

use std::sync::Arc;

use contracts::*;
use sc_clock::Timestamp;
use uuid::Uuid;

use super::gates::{CURRENT_REVISION, Gate};
use crate::harness::shared_tree::RecordingSharedTree;

#[contracts::async_trait]
impl SharedTree for Gate<RecordingSharedTree> {
    async fn live_tops(&self, tops: &[(Uuid, Uuid)]) -> Result<Vec<NodeView>, TreeReaderError> {
        self.inner.live_tops(tops).await
    }

    async fn get_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<NodeView, TreeReaderError> {
        if !self.admit("SharedTree::get_node", scope.member(), &[node_id]) {
            return Err(TreeReaderError::NotFound);
        }
        self.inner.get_node(scope, node_id).await
    }

    async fn list_children(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError> {
        if !self.admit("SharedTree::list_children", scope.member(), &[folder_id]) {
            return Err(TreeReaderError::NotFound);
        }
        self.inner
            .list_children(scope, folder_id, after_name_key, limit)
            .await
    }

    async fn list_folders(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError> {
        if !self.admit("SharedTree::list_folders", scope.member(), &[folder_id]) {
            return Err(TreeReaderError::NotFound);
        }
        self.inner
            .list_folders(scope, folder_id, after_name_key, limit)
            .await
    }

    async fn watch_folder(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
    ) -> Result<FolderWatch, FolderWatchError> {
        self.inner.watch_folder(scope, folder_id).await
    }

    async fn folder_changes(
        &self,
        scope: &SharedScope,
        watch: &mut FolderWatch,
    ) -> Result<FolderChanges, FolderWatchError> {
        self.inner.folder_changes(scope, watch).await
    }

    async fn resolve_live_file(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<LiveFileLookup, TreeReaderError> {
        if !self.admit("SharedTree::resolve_live_file", scope.member(), &[node_id]) {
            return Err(TreeReaderError::NotFound);
        }
        self.inner.resolve_live_file(scope, node_id).await
    }

    async fn get_revision(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<RevisionView, TreeReaderError> {
        if !self.admit("SharedTree::get_revision", scope.member(), &[revision_id]) {
            return Err(TreeReaderError::NotFound);
        }
        self.inner.get_revision(scope, revision_id).await
    }

    async fn file_to_save(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<Option<Uuid>, TreeReaderError> {
        self.inner.file_to_save(scope, revision_id).await
    }

    async fn create_folder(
        &self,
        scope: &SharedScope,
        parent_id: Uuid,
        name: &str,
    ) -> Result<NodeView, TreeServiceError> {
        if !self.admit("SharedTree::create_folder", scope.member(), &[parent_id]) {
            return Err(TreeServiceError::NotFound);
        }
        self.inner.create_folder(scope, parent_id, name).await
    }

    async fn update_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        new_name: Option<&str>,
        new_parent: Option<Uuid>,
    ) -> Result<NodeView, TreeServiceError> {
        let ids: Vec<Uuid> = [node_id].into_iter().chain(new_parent).collect();
        if !self.admit("SharedTree::update_node", scope.member(), &ids) {
            return Err(TreeServiceError::NotFound);
        }
        self.inner
            .update_node(scope, node_id, new_name, new_parent)
            .await
    }

    async fn delete_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<(), TreeServiceError> {
        let ids: Vec<Uuid> = [node_id].into_iter().chain(base_revision).collect();
        if !self.admit("SharedTree::delete_node", scope.member(), &ids) {
            if !self.owns(scope.member(), node_id) {
                return Err(TreeServiceError::NotFound);
            }
            return Err(TreeServiceError::EditedSince {
                current_revision: CURRENT_REVISION,
            });
        }
        self.inner.delete_node(scope, node_id, base_revision).await
    }

    async fn publish(
        &self,
        scope: &SharedScope,
        label: &str,
        entries: Vec<PublishEntry>,
        effects: Vec<Arc<dyn CommitEffect>>,
        now: Timestamp,
    ) -> Result<PublishResult, TreeCommitError> {
        self.inner
            .publish(scope, label, entries, effects, now)
            .await
    }
}
