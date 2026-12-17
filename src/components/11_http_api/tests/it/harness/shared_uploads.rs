//! The stub of 03's uploads for a member of a share. Written out, because its methods take a body stream and have two
//! error types. A log line starts with the owner and the member of the scope; a body is logged as its byte count.

use std::fmt::Debug;
use std::sync::Arc;

use contracts::*;
use sc_ids::Hash32;
use uuid::Uuid;

use super::recording_stream::drain;
use super::script::{Script, unscripted};

pub struct RecordingSharedUploads(Script);

impl RecordingSharedUploads {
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
impl SharedUploads for RecordingSharedUploads {
    async fn start_upload(
        &self,
        scope: &SharedScope,
        request: StartUpload,
    ) -> Result<StartUploadOutcome, UploadError> {
        let key = "SharedUploads::start_upload";
        self.answer(key, scope, (request,), UploadError::Unexpected)
    }

    async fn get_upload(
        &self,
        scope: &SharedScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError> {
        let key = "SharedUploads::get_upload";
        self.answer(key, scope, (upload_id,), UploadError::Unexpected)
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
        let key = "SharedUploads::put_block";
        let bytes = drain(body).await;
        let arguments = (upload_id, index, expected_hash.to_string(), length, bytes);
        self.answer(key, scope, arguments, UploadError::Unexpected)
    }

    async fn abort_upload(&self, scope: &SharedScope, upload_id: Uuid) -> Result<(), UploadError> {
        let key = "SharedUploads::abort_upload";
        self.answer(key, scope, (upload_id,), UploadError::Unexpected)
    }

    async fn stage_small(
        &self,
        scope: &SharedScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError> {
        let key = "SharedUploads::stage_small";
        let bytes = drain(body).await;
        let hash = expected_hash.map(|hash| hash.to_string());
        self.answer(
            key,
            scope,
            (staged_key, hash, length, bytes),
            UploadError::Unexpected,
        )
    }

    async fn commit_upload(
        &self,
        scope: &SharedScope,
        label: &str,
        request: CommitUpload,
    ) -> Result<Committed, CommitServiceError> {
        let key = "SharedUploads::commit_upload";
        self.answer(key, scope, (label, request), CommitServiceError::Unexpected)
    }

    async fn commit_batch(
        &self,
        scope: &SharedScope,
        label: &str,
        request: BatchCommit,
    ) -> Result<BatchResult, CommitServiceError> {
        let key = "SharedUploads::commit_batch";
        self.answer(key, scope, (label, request), CommitServiceError::Unexpected)
    }
}
