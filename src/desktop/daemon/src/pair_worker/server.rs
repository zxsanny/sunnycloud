use std::future::Future;
use std::sync::Arc;

use sync_core::{
    BatchRunError, BatchSink, CheckpointStore, DownloadSink, FileSource, HashCheckpoint,
    HashedFile, HttpSyncClient, ProgressSink, SkippedFile, SmallFile, SyncApi, SyncError,
    UploadRequest, Verified,
};
use sync_core_proto::{
    CommitOutcome, FileHash, ListingPage, NodeView, PageToken, RevisionRef, RevisionView,
};
use uuid::Uuid;

type Answer<T> = Result<T, SyncError>;

/// The calls of sync-core the pair worker and the change applier make. `upload` and the two batch calls are not part of
/// [`SyncApi`], so they name their own set and tests fake just that.
pub trait PairServer: Send + Sync + 'static {
    fn list_children(
        &self,
        node: Uuid,
        after: Option<PageToken>,
    ) -> impl Future<Output = Answer<ListingPage>> + Send;

    /// `NotFound` when the server does not have the revision.
    fn get_revision(&self, revision: Uuid) -> impl Future<Output = Answer<RevisionView>> + Send;

    fn create_folder(
        &self,
        parent: Uuid,
        name: &str,
    ) -> impl Future<Output = Answer<NodeView>> + Send;

    fn move_node(
        &self,
        node: Uuid,
        parent: Uuid,
        name: &str,
    ) -> impl Future<Output = Answer<NodeView>> + Send;

    fn delete_node(
        &self,
        node: Uuid,
        base_revision: Option<Uuid>,
    ) -> impl Future<Output = Answer<()>> + Send;

    fn lookup_revisions(
        &self,
        hash: FileHash,
    ) -> impl Future<Output = Answer<Vec<RevisionRef>>> + Send;

    fn hash_file(
        &self,
        source: Arc<dyn FileSource>,
        checkpoint: HashCheckpoint,
    ) -> impl Future<Output = Answer<HashedFile>> + Send;

    fn download(
        &self,
        revision: RevisionRef,
        sink: Arc<dyn DownloadSink>,
    ) -> impl Future<Output = Answer<Verified>> + Send;

    fn upload(
        &self,
        request: UploadRequest,
        checkpoints: Arc<dyn CheckpointStore>,
    ) -> impl Future<Output = Answer<CommitOutcome>> + Send;

    fn upload_small(
        &self,
        files: Vec<SmallFile>,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> impl Future<Output = Result<Vec<SkippedFile>, BatchRunError>> + Send;

    fn resume_batches(
        &self,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> impl Future<Output = Result<(), BatchRunError>> + Send;
}

impl PairServer for HttpSyncClient {
    async fn list_children(&self, node: Uuid, after: Option<PageToken>) -> Answer<ListingPage> {
        SyncApi::list_children(self, node, after.as_ref()).await
    }

    async fn get_revision(&self, revision: Uuid) -> Answer<RevisionView> {
        SyncApi::get_revision(self, revision).await
    }

    async fn create_folder(&self, parent: Uuid, name: &str) -> Answer<NodeView> {
        SyncApi::create_folder(self, parent, name).await
    }

    async fn move_node(&self, node: Uuid, parent: Uuid, name: &str) -> Answer<NodeView> {
        SyncApi::move_node(self, node, parent, name).await
    }

    async fn delete_node(&self, node: Uuid, base_revision: Option<Uuid>) -> Answer<()> {
        SyncApi::delete_node(self, node, base_revision).await
    }

    async fn lookup_revisions(&self, hash: FileHash) -> Answer<Vec<RevisionRef>> {
        SyncApi::lookup_revisions(self, &[hash]).await
    }

    async fn hash_file(
        &self,
        source: Arc<dyn FileSource>,
        checkpoint: HashCheckpoint,
    ) -> Answer<HashedFile> {
        SyncApi::hash_file(self, source, None, Arc::new(NoProgress), checkpoint).await
    }

    async fn download(
        &self,
        revision: RevisionRef,
        sink: Arc<dyn DownloadSink>,
    ) -> Answer<Verified> {
        SyncApi::download(self, &revision, sink, 0).await
    }

    async fn upload(
        &self,
        request: UploadRequest,
        checkpoints: Arc<dyn CheckpointStore>,
    ) -> Answer<CommitOutcome> {
        Self::upload(self, request, checkpoints, Arc::new(NoProgress)).await
    }

    async fn upload_small(
        &self,
        files: Vec<SmallFile>,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> Result<Vec<SkippedFile>, BatchRunError> {
        Self::upload_small(self, files, checkpoints, sink).await
    }

    async fn resume_batches(
        &self,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> Result<(), BatchRunError> {
        Self::resume_batches(self, checkpoints, sink).await
    }
}

/// Progress reaches the status view with AZ-3917.
struct NoProgress;

impl ProgressSink for NoProgress {
    fn on_progress(&self, _done: u64, _total: u64) {}
}
