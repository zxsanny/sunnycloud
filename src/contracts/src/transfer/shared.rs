//! `SharedUploads`: uploads of a member into a shared folder or file (ADR-020).

use async_trait::async_trait;
use sc_ids::Hash32;
use uuid::Uuid;

use super::commit::{BatchCommit, BatchResult, CommitServiceError, CommitUpload, Committed};
use super::upload::{BlockAck, Staged, StartUpload, StartUploadOutcome, UploadError, UploadState};
use crate::blob::ByteStream;
use crate::sharing::SharedScope;

/// The calls of `UploadService` and `CommitService` for a member of a share. The bytes count against the owner's
/// quota; sessions, staged files, commit ids and the limits on parallel work are the member's own.
///
/// A viewer is `Forbidden`. An ended share is `NotFound` for a start, a staged file, an abort, a commit and the
/// block that saves the progress; `UserShareService::open` refuses every later request. A started upload then
/// expires as usual.
#[async_trait]
pub trait SharedUploads: Send + Sync {
    /// With a `base_revision` of a file in the share, `parent_id` is not looked at: the parent of a shared file is
    /// outside the share.
    async fn start_upload(
        &self,
        scope: &SharedScope,
        request: StartUpload,
    ) -> Result<StartUploadOutcome, UploadError>;

    async fn get_upload(
        &self,
        scope: &SharedScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError>;

    async fn put_block(
        &self,
        scope: &SharedScope,
        upload_id: Uuid,
        index: u32,
        expected_hash: Hash32,
        body: ByteStream,
        length: u64,
    ) -> Result<BlockAck, UploadError>;

    async fn abort_upload(&self, scope: &SharedScope, upload_id: Uuid) -> Result<(), UploadError>;

    async fn stage_small(
        &self,
        scope: &SharedScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError>;

    /// `label` names the member in conflict copies. A `base_revision` whose file has left the share is ignored: the
    /// file is saved as a new one under `parent_id`. For a file shared on its own every save with a `base_revision`
    /// goes to that file; `conflict_copy` is then the file itself, because the copy is outside the share.
    async fn commit_upload(
        &self,
        scope: &SharedScope,
        label: &str,
        request: CommitUpload,
    ) -> Result<Committed, CommitServiceError>;

    /// As `commit_upload` for each entry.
    async fn commit_batch(
        &self,
        scope: &SharedScope,
        label: &str,
        request: BatchCommit,
    ) -> Result<BatchResult, CommitServiceError>;
}
