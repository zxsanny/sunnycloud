//! The per-account fake of 03's uploads for a member of a share. Its caller is the member of the scope, so in the
//! matrix an id that is not the member's own is an upload of someone else, or lies outside the share.

use contracts::*;
use sc_ids::Hash32;
use uuid::Uuid;

use super::gates::{CURRENT_REVISION, Gate};
use crate::harness::shared_uploads::RecordingSharedUploads;

#[contracts::async_trait]
impl SharedUploads for Gate<RecordingSharedUploads> {
    async fn start_upload(
        &self,
        scope: &SharedScope,
        request: StartUpload,
    ) -> Result<StartUploadOutcome, UploadError> {
        let ids: Vec<Uuid> = [request.parent_id]
            .into_iter()
            .chain(request.base_revision)
            .collect();
        if !self.admit("SharedUploads::start_upload", scope.member(), &ids) {
            return Err(UploadError::ParentNotFound);
        }
        self.inner.start_upload(scope, request).await
    }

    async fn get_upload(
        &self,
        scope: &SharedScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError> {
        if !self.admit("SharedUploads::get_upload", scope.member(), &[upload_id]) {
            return Err(UploadError::UploadNotFound);
        }
        self.inner.get_upload(scope, upload_id).await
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
        if !self.admit("SharedUploads::put_block", scope.member(), &[upload_id]) {
            return Err(UploadError::UploadNotFound);
        }
        self.inner
            .put_block(scope, upload_id, index, expected_hash, body, length)
            .await
    }

    async fn abort_upload(&self, scope: &SharedScope, upload_id: Uuid) -> Result<(), UploadError> {
        if !self.admit("SharedUploads::abort_upload", scope.member(), &[upload_id]) {
            return Err(UploadError::UploadNotFound);
        }
        self.inner.abort_upload(scope, upload_id).await
    }

    /// A key of somebody else is a fresh key of the member.
    async fn stage_small(
        &self,
        scope: &SharedScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError> {
        self.admit("SharedUploads::stage_small", scope.member(), &[staged_key]);
        self.inner
            .stage_small(scope, staged_key, expected_hash, body, length)
            .await
    }

    async fn commit_upload(
        &self,
        scope: &SharedScope,
        label: &str,
        request: CommitUpload,
    ) -> Result<Committed, CommitServiceError> {
        let member = scope.member();
        let ids: Vec<Uuid> = [request.upload_id, request.parent_id]
            .into_iter()
            .chain(request.base_revision)
            .collect();
        if self.admit("SharedUploads::commit_upload", member, &ids) {
            return self.inner.commit_upload(scope, label, request).await;
        }
        if !self.owns(member, request.upload_id) {
            return Err(CommitServiceError::UploadNotFound);
        }
        if !self.owns(member, request.parent_id) {
            return Err(CommitServiceError::ParentNotFound);
        }
        // A base revision of a file outside the share is ignored: the target is a new file (user_shares.md).
        let request = CommitUpload {
            base_revision: None,
            ..request
        };
        self.inner.commit_upload(scope, label, request).await
    }

    /// An entry naming an id that is not the member's fails alone, inside a 200.
    async fn commit_batch(
        &self,
        scope: &SharedScope,
        label: &str,
        request: BatchCommit,
    ) -> Result<BatchResult, CommitServiceError> {
        let member = scope.member();
        let ids: Vec<Uuid> = request
            .entries
            .iter()
            .flat_map(|entry| {
                [entry.staged_key, entry.parent_id]
                    .into_iter()
                    .chain(entry.base_revision)
            })
            .collect();
        if self.admit("SharedUploads::commit_batch", member, &ids) {
            return self.inner.commit_batch(scope, label, request).await;
        }
        let per_entry = request
            .entries
            .iter()
            .map(|entry| {
                if !self.owns(member, entry.staged_key) {
                    BatchEntryResult::Failed(EntryError::UploadNotFound)
                } else if !self.owns(member, entry.parent_id) {
                    BatchEntryResult::Failed(EntryError::ParentNotFound)
                } else {
                    BatchEntryResult::Committed(Committed {
                        node_id: entry.parent_id,
                        revision_id: CURRENT_REVISION,
                        conflict_copy: None,
                    })
                }
            })
            .collect();
        Ok(BatchResult { per_entry })
    }
}
