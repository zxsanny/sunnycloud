//! `SharedUploads` (ADR-020, contract `user_shares.md`): the uploads and commits of [`PgUploadService`] for a member
//! of a share, run with [`Access::Shared`].

use std::sync::Arc;

use contracts::{
    BatchCommit, BatchResult, BlockAck, ByteStream, CommitServiceError, CommitUpload, Committed,
    ShareGuard, ShareRole, SharedScope, SharedTree, SharedUploads, Staged, StartUpload,
    StartUploadOutcome, UploadError, UploadState, async_trait,
};
use sc_ids::Hash32;
use uuid::Uuid;

use crate::access::Access;
use crate::commit::session_error;
use crate::upload::PgUploadService;

pub struct PgSharedUploads {
    uploads: Arc<PgUploadService>,
    tree: Arc<dyn SharedTree>,
    guard: Arc<dyn ShareGuard>,
}

impl PgSharedUploads {
    pub fn new(
        uploads: Arc<PgUploadService>,
        tree: Arc<dyn SharedTree>,
        guard: Arc<dyn ShareGuard>,
    ) -> Self {
        PgSharedUploads {
            uploads,
            tree,
            guard,
        }
    }

    /// The role as it was when the scope was opened, before anything is read; the guard reads it again.
    fn access<'a>(&'a self, scope: &'a SharedScope) -> Result<Access<'a>, UploadError> {
        match scope.role() {
            ShareRole::Viewer => Err(UploadError::Forbidden),
            ShareRole::Editor => Ok(Access::Shared {
                scope,
                tree: self.tree.as_ref(),
                guard: self.guard.as_ref(),
            }),
        }
    }
}

#[async_trait]
impl SharedUploads for PgSharedUploads {
    async fn start_upload(
        &self,
        scope: &SharedScope,
        request: StartUpload,
    ) -> Result<StartUploadOutcome, UploadError> {
        let access = self.access(scope)?;
        self.uploads.start_upload_as(access, request).await
    }

    async fn get_upload(
        &self,
        scope: &SharedScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError> {
        let access = self.access(scope)?;
        self.uploads.get_upload_of(access.sender(), upload_id).await
    }

    async fn put_block(
        &self,
        scope: &SharedScope,
        upload_id: Uuid,
        index: u32,
        expected_hash: Hash32,
        body: ByteStream,
        length: u64,
    ) -> Result<BlockAck, UploadError> {
        let access = self.access(scope)?;
        self.uploads
            .put_block_as(access, upload_id, index, expected_hash, body, length)
            .await
    }

    async fn abort_upload(&self, scope: &SharedScope, upload_id: Uuid) -> Result<(), UploadError> {
        let access = self.access(scope)?;
        self.uploads.abort_upload_as(access, upload_id).await
    }

    async fn stage_small(
        &self,
        scope: &SharedScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError> {
        let access = self.access(scope)?;
        self.uploads
            .stage_small_as(access, staged_key, expected_hash, body, length)
            .await
    }

    async fn commit_upload(
        &self,
        scope: &SharedScope,
        label: &str,
        request: CommitUpload,
    ) -> Result<Committed, CommitServiceError> {
        let access = self.access(scope).map_err(session_error)?;
        self.uploads.commit_upload_as(access, label, request).await
    }

    async fn commit_batch(
        &self,
        scope: &SharedScope,
        label: &str,
        request: BatchCommit,
    ) -> Result<BatchResult, CommitServiceError> {
        let access = self.access(scope).map_err(session_error)?;
        self.uploads.commit_batch_as(access, label, request).await
    }
}
