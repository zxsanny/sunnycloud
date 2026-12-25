//! The stub of 02's tree for a member of a share, as `recording_port!` makes one for the other ports. Written out,
//! because its methods have different error types. A log line starts with the owner and the member of the scope.

use std::fmt::Debug;
use std::sync::Arc;

use contracts::*;
use sc_clock::Timestamp;
use uuid::Uuid;

use super::script::{Script, unscripted};

pub struct RecordingSharedTree(Script);

impl RecordingSharedTree {
    pub fn new(script: &Script) -> Arc<Self> {
        Arc::new(Self(script.clone()))
    }

    fn answer<T: Send + 'static, E: Send + 'static>(
        &self,
        key: &'static str,
        scope: &SharedScope,
        arguments: impl Debug,
        unexpected: fn(Fault) -> E,
    ) -> Result<T, E> {
        self.0.record(format!(
            "{key} {} {} {arguments:?}",
            scope.owner(),
            scope.member()
        ));
        self.0
            .take::<Result<T, E>>(key)
            .unwrap_or_else(|| Err(unexpected(unscripted(key))))
    }
}

#[contracts::async_trait]
impl SharedTree for RecordingSharedTree {
    async fn live_tops(&self, _tops: &[(Uuid, Uuid)]) -> Result<Vec<NodeView>, TreeReaderError> {
        Err(TreeReaderError::Unexpected(unscripted(
            "SharedTree::live_tops",
        )))
    }

    async fn get_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<NodeView, TreeReaderError> {
        let key = "SharedTree::get_node";
        self.answer(key, scope, (node_id,), TreeReaderError::Unexpected)
    }

    async fn list_children(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError> {
        let key = "SharedTree::list_children";
        let arguments = (folder_id, after_name_key, limit);
        self.answer(key, scope, arguments, TreeReaderError::Unexpected)
    }

    async fn list_folders(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError> {
        let key = "SharedTree::list_folders";
        let arguments = (folder_id, after_name_key, limit);
        self.answer(key, scope, arguments, TreeReaderError::Unexpected)
    }

    async fn watch_folder(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
    ) -> Result<FolderWatch, FolderWatchError> {
        let key = "SharedTree::watch_folder";
        self.answer(key, scope, (folder_id,), FolderWatchError::Unexpected)
    }

    async fn folder_changes(
        &self,
        scope: &SharedScope,
        watch: &mut FolderWatch,
    ) -> Result<FolderChanges, FolderWatchError> {
        let key = "SharedTree::folder_changes";
        let arguments = (watch.folder_id, watch.seq);
        self.answer(key, scope, arguments, FolderWatchError::Unexpected)
    }

    async fn resolve_live_file(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<LiveFileLookup, TreeReaderError> {
        let key = "SharedTree::resolve_live_file";
        self.answer(key, scope, (node_id,), TreeReaderError::Unexpected)
    }

    async fn get_revision(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<RevisionView, TreeReaderError> {
        let key = "SharedTree::get_revision";
        self.answer(key, scope, (revision_id,), TreeReaderError::Unexpected)
    }

    async fn file_to_save(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<Option<Uuid>, TreeReaderError> {
        let key = "SharedTree::file_to_save";
        self.answer(key, scope, (revision_id,), TreeReaderError::Unexpected)
    }

    async fn create_folder(
        &self,
        scope: &SharedScope,
        parent_id: Uuid,
        name: &str,
    ) -> Result<NodeView, TreeServiceError> {
        let key = "SharedTree::create_folder";
        self.answer(key, scope, (parent_id, name), TreeServiceError::Unexpected)
    }

    async fn update_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        new_name: Option<&str>,
        new_parent: Option<Uuid>,
    ) -> Result<NodeView, TreeServiceError> {
        let key = "SharedTree::update_node";
        let arguments = (node_id, new_name, new_parent);
        self.answer(key, scope, arguments, TreeServiceError::Unexpected)
    }

    async fn delete_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<(), TreeServiceError> {
        let key = "SharedTree::delete_node";
        let arguments = (node_id, base_revision);
        self.answer(key, scope, arguments, TreeServiceError::Unexpected)
    }

    async fn publish(
        &self,
        _scope: &SharedScope,
        _label: &str,
        _entries: Vec<PublishEntry>,
        _effects: Vec<Arc<dyn CommitEffect>>,
        _now: Timestamp,
    ) -> Result<PublishResult, TreeCommitError> {
        Err(TreeCommitError::Unexpected(unscripted(
            "SharedTree::publish",
        )))
    }
}
