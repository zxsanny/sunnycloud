//! The stub of 03's uploads through an upload link, written out like the one for a member of a share. A log line starts
//! with the link, its folder and the visitor's address; a body is logged as its byte count.

use std::fmt::Debug;
use std::sync::Arc;

use contracts::*;
use sc_ids::Hash32;
use uuid::Uuid;

use super::recording_stream::drain;
use super::script::{Script, unscripted};

pub struct RecordingLinkUploads(Script);

impl RecordingLinkUploads {
    pub fn new(script: &Script) -> Arc<Self> {
        Arc::new(Self(script.clone()))
    }

    fn answer<T: Send + 'static, E: Send + 'static>(
        &self,
        key: &'static str,
        scope: &UploadLinkScope,
        arguments: impl Debug,
        unexpected: fn(Fault) -> E,
    ) -> Result<T, E> {
        self.0.record(format!(
            "{key} {} {} {} {arguments:?}",
            scope.link_id, scope.folder, scope.client_ip
        ));
        self.0
            .take::<Result<T, E>>(key)
            .unwrap_or_else(|| Err(unexpected(unscripted(key))))
    }
}

#[contracts::async_trait]
impl LinkUploads for RecordingLinkUploads {
    async fn start_upload(
        &self,
        scope: &UploadLinkScope,
        request: StartLinkUpload,
    ) -> Result<LinkUploadOutcome, UploadError> {
        let key = "LinkUploads::start_upload";
        self.answer(key, scope, (request,), UploadError::Unexpected)
    }

    async fn get_upload(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError> {
        let key = "LinkUploads::get_upload";
        self.answer(key, scope, (upload_id,), UploadError::Unexpected)
    }

    async fn put_block(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
        index: u32,
        expected_hash: Hash32,
        body: ByteStream,
        length: u64,
    ) -> Result<BlockAck, UploadError> {
        let key = "LinkUploads::put_block";
        let bytes = drain(body).await;
        let arguments = (upload_id, index, expected_hash.to_string(), length, bytes);
        self.answer(key, scope, arguments, UploadError::Unexpected)
    }

    async fn abort_upload(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
    ) -> Result<(), UploadError> {
        let key = "LinkUploads::abort_upload";
        self.answer(key, scope, (upload_id,), UploadError::Unexpected)
    }

    async fn stage_small(
        &self,
        scope: &UploadLinkScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError> {
        let key = "LinkUploads::stage_small";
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
        scope: &UploadLinkScope,
        request: CommitLinkUpload,
    ) -> Result<(), CommitServiceError> {
        let key = "LinkUploads::commit_upload";
        self.answer(key, scope, (request,), CommitServiceError::Unexpected)
    }

    async fn commit_batch(
        &self,
        scope: &UploadLinkScope,
        request: CommitLinkBatch,
    ) -> Result<Vec<Result<(), EntryError>>, CommitServiceError> {
        let key = "LinkUploads::commit_batch";
        self.answer(key, scope, (request,), CommitServiceError::Unexpected)
    }
}
