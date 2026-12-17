//! The part of `sync-core` the backup loop drives. `upload`, `upload_small` and `resume_batches` are inherent methods
//! of `HttpSyncClient` and not of `SyncApi` (`sync_api.md` open point 9), so this narrow trait is the seam that
//! unit tests fake; `HttpSyncClient` is its one production implementation.

use std::sync::Arc;

use sync_core::{
    BatchRunError, BatchSink, BoxFuture, CheckpointStore, FileSource, HashCheckpoint, HashedFile,
    HttpSyncClient, ProgressSink, ServerCertificates, SkippedFile, SmallFile, SyncApi, SyncError,
    UploadRequest,
};
use sync_core_proto::{
    AccountView, CommitOutcome, FileHash, ListingPage, NodeView, PageToken, RevisionRef,
    SessionTokens,
};
use uuid::Uuid;

pub trait BackupApi: Send + Sync {
    /// Ends every operation in flight with `Cancelled`; nothing is sent afterwards. The sync client stays cancelled
    /// for good, so a `Backup` that was cancelled is not run again over the same client.
    fn cancel(&self);

    /// The server's `batch_max_entries`, learnt at connect.
    fn batch_commit_max(&self) -> usize;

    fn root_node(&self) -> BoxFuture<'_, Result<NodeView, SyncError>>;

    fn account(&self) -> BoxFuture<'_, Result<AccountView, SyncError>>;

    fn list_children<'a>(
        &'a self,
        node: Uuid,
        after: Option<&'a PageToken>,
    ) -> BoxFuture<'a, Result<ListingPage, SyncError>>;

    /// The live files with these contents, wherever they are in the account.
    fn lookup_revisions<'a>(
        &'a self,
        hashes: &'a [FileHash],
    ) -> BoxFuture<'a, Result<Vec<RevisionRef>, SyncError>>;

    fn create_folder<'a>(
        &'a self,
        parent: Uuid,
        name: &'a str,
    ) -> BoxFuture<'a, Result<NodeView, SyncError>>;

    fn hash_file<'a>(
        &'a self,
        source: Arc<dyn FileSource>,
        progress: Arc<dyn ProgressSink>,
        checkpoint: HashCheckpoint,
    ) -> BoxFuture<'a, Result<HashedFile, SyncError>>;

    fn upload(
        &self,
        request: UploadRequest,
        checkpoints: Arc<dyn CheckpointStore>,
        progress: Arc<dyn ProgressSink>,
    ) -> BoxFuture<'_, Result<CommitOutcome, SyncError>>;

    fn upload_small(
        &self,
        files: Vec<SmallFile>,
        store: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> BoxFuture<'_, Result<Vec<SkippedFile>, BatchRunError>>;

    fn resume_batches(
        &self,
        store: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> BoxFuture<'_, Result<(), BatchRunError>>;
}

/// The sign-in calls of a connected client, beside those of the loop. `HttpSyncClient` is its one production
/// implementation.
pub trait SessionApi: BackupApi {
    /// What the server showed to prove who it is; `None` over the plain HTTP of a debug build.
    fn server_certificates(&self) -> Option<ServerCertificates>;

    /// The client itself, for the calls of the vault; a test double has none.
    fn sync_client(self: Arc<Self>) -> Option<Arc<HttpSyncClient>> {
        None
    }

    /// Needs no credential.
    fn exchange_code<'a>(
        &'a self,
        code: &'a str,
        code_verifier: &'a str,
    ) -> BoxFuture<'a, Result<SessionTokens, SyncError>>;

    fn refresh(&self) -> BoxFuture<'_, Result<(), SyncError>>;

    /// Revokes the session on the server.
    fn sign_out(&self) -> BoxFuture<'_, Result<(), SyncError>>;
}

impl SessionApi for HttpSyncClient {
    fn server_certificates(&self) -> Option<ServerCertificates> {
        HttpSyncClient::server_certificates(self)
    }

    fn sync_client(self: Arc<Self>) -> Option<Arc<HttpSyncClient>> {
        Some(self)
    }

    fn exchange_code<'a>(
        &'a self,
        code: &'a str,
        code_verifier: &'a str,
    ) -> BoxFuture<'a, Result<SessionTokens, SyncError>> {
        SyncApi::exchange_mobile_code(self, code, code_verifier)
    }

    fn refresh(&self) -> BoxFuture<'_, Result<(), SyncError>> {
        SyncApi::refresh(self)
    }

    fn sign_out(&self) -> BoxFuture<'_, Result<(), SyncError>> {
        SyncApi::sign_out(self)
    }
}

impl BackupApi for HttpSyncClient {
    fn cancel(&self) {
        SyncApi::cancel(self);
    }

    fn batch_commit_max(&self) -> usize {
        usize::try_from(self.limits().batch_max_entries).unwrap_or(usize::MAX)
    }

    fn root_node(&self) -> BoxFuture<'_, Result<NodeView, SyncError>> {
        SyncApi::root_node(self)
    }

    fn account(&self) -> BoxFuture<'_, Result<AccountView, SyncError>> {
        Box::pin(HttpSyncClient::account(self))
    }

    fn list_children<'a>(
        &'a self,
        node: Uuid,
        after: Option<&'a PageToken>,
    ) -> BoxFuture<'a, Result<ListingPage, SyncError>> {
        SyncApi::list_children(self, node, after)
    }

    fn lookup_revisions<'a>(
        &'a self,
        hashes: &'a [FileHash],
    ) -> BoxFuture<'a, Result<Vec<RevisionRef>, SyncError>> {
        SyncApi::lookup_revisions(self, hashes)
    }

    fn create_folder<'a>(
        &'a self,
        parent: Uuid,
        name: &'a str,
    ) -> BoxFuture<'a, Result<NodeView, SyncError>> {
        SyncApi::create_folder(self, parent, name)
    }

    fn hash_file<'a>(
        &'a self,
        source: Arc<dyn FileSource>,
        progress: Arc<dyn ProgressSink>,
        checkpoint: HashCheckpoint,
    ) -> BoxFuture<'a, Result<HashedFile, SyncError>> {
        SyncApi::hash_file(self, source, None, progress, checkpoint)
    }

    fn upload(
        &self,
        request: UploadRequest,
        checkpoints: Arc<dyn CheckpointStore>,
        progress: Arc<dyn ProgressSink>,
    ) -> BoxFuture<'_, Result<CommitOutcome, SyncError>> {
        Box::pin(HttpSyncClient::upload(self, request, checkpoints, progress))
    }

    fn upload_small(
        &self,
        files: Vec<SmallFile>,
        store: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> BoxFuture<'_, Result<Vec<SkippedFile>, BatchRunError>> {
        Box::pin(HttpSyncClient::upload_small(self, files, store, sink))
    }

    fn resume_batches(
        &self,
        store: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> BoxFuture<'_, Result<(), BatchRunError>> {
        Box::pin(HttpSyncClient::resume_batches(self, store, sink))
    }
}
