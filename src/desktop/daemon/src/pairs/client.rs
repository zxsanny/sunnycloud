use std::future::Future;
use std::sync::Arc;

use sync_core::{
    BatchRunError, BatchSink, CheckpointStore, DownloadSink, FileSource, HashCheckpoint,
    HashedFile, SkippedFile, SmallFile, SyncError, UploadRequest, Verified,
};
use sync_core_proto::{
    CommitOutcome, FileHash, ListingPage, NodeView, PageToken, RevisionRef, RevisionView,
};
use tokio::sync::watch;
use uuid::Uuid;

use crate::auth::Session;
use crate::pair_worker::PairServer;

type Answer<T> = Result<T, SyncError>;

/// The server as one pair sees it: every call ends with `Cancelled` as soon as the pair is paused or stopped, so the
/// work that made it ends in the ordinary way. A refused token signs the user out.
pub struct PairClient<S> {
    pub(super) server: Arc<S>,
    pub(super) session: Arc<Session>,
    pub(super) may_run: watch::Receiver<bool>,
}

impl<S> PairClient<S> {
    async fn call<T>(&self, call: impl Future<Output = Answer<T>> + Send) -> Answer<T> {
        let answer = self.unless_stopped(call).await;
        let answer = answer.unwrap_or(Err(SyncError::Cancelled));
        if let Err(error) = &answer {
            self.session.note_sync_error(error);
        }
        answer
    }

    async fn batch<T>(
        &self,
        call: impl Future<Output = Result<T, BatchRunError>> + Send,
    ) -> Result<T, BatchRunError> {
        let answer = self.unless_stopped(call).await;
        let answer = answer.unwrap_or(Err(BatchRunError::Sync(SyncError::Cancelled)));
        if let Err(BatchRunError::Sync(error)) = &answer {
            self.session.note_sync_error(error);
        }
        answer
    }

    async fn unless_stopped<T>(&self, call: impl Future<Output = T> + Send) -> Option<T> {
        let mut may_run = self.may_run.clone();
        tokio::select! {
            biased;
            _ = may_run.wait_for(|may_run| !may_run) => None,
            answer = call => Some(answer),
        }
    }
}

impl<S: PairServer> PairServer for PairClient<S> {
    async fn list_children(&self, node: Uuid, after: Option<PageToken>) -> Answer<ListingPage> {
        self.call(self.server.list_children(node, after)).await
    }

    async fn get_revision(&self, revision: Uuid) -> Answer<RevisionView> {
        self.call(self.server.get_revision(revision)).await
    }

    async fn create_folder(&self, parent: Uuid, name: &str) -> Answer<NodeView> {
        self.call(self.server.create_folder(parent, name)).await
    }

    async fn move_node(&self, node: Uuid, parent: Uuid, name: &str) -> Answer<NodeView> {
        self.call(self.server.move_node(node, parent, name)).await
    }

    async fn delete_node(&self, node: Uuid, base_revision: Option<Uuid>) -> Answer<()> {
        self.call(self.server.delete_node(node, base_revision))
            .await
    }

    async fn lookup_revisions(&self, hash: FileHash) -> Answer<Vec<RevisionRef>> {
        self.call(self.server.lookup_revisions(hash)).await
    }

    async fn hash_file(
        &self,
        source: Arc<dyn FileSource>,
        checkpoint: HashCheckpoint,
    ) -> Answer<HashedFile> {
        self.call(self.server.hash_file(source, checkpoint)).await
    }

    async fn download(
        &self,
        revision: RevisionRef,
        sink: Arc<dyn DownloadSink>,
    ) -> Answer<Verified> {
        self.call(self.server.download(revision, sink)).await
    }

    async fn upload(
        &self,
        request: UploadRequest,
        checkpoints: Arc<dyn CheckpointStore>,
    ) -> Answer<CommitOutcome> {
        self.call(self.server.upload(request, checkpoints)).await
    }

    async fn upload_small(
        &self,
        files: Vec<SmallFile>,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> Result<Vec<SkippedFile>, BatchRunError> {
        self.batch(self.server.upload_small(files, checkpoints, sink))
            .await
    }

    async fn resume_batches(
        &self,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> Result<(), BatchRunError> {
        self.batch(self.server.resume_batches(checkpoints, sink))
            .await
    }
}
