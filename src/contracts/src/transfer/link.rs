//! `LinkUploads`: uploads of a visitor without an account through an upload link (ADR-027).

use async_trait::async_trait;
use sc_clock::Timestamp;
use sc_ids::Hash32;
use uuid::Uuid;

use super::commit::{CommitServiceError, EntryError};
use super::upload::{BlockAck, Staged, Started, UploadError, UploadState};
use crate::blob::ByteStream;
use crate::sharing::UploadLinkScope;

/// A visitor names neither a folder nor a file that exists: every file is a new one in the link's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartLinkUpload {
    pub name: String,
    pub declared_size: i64,
    pub client_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkUploadOutcome {
    Started(Started),
    /// The upload under this `client_key` was finished before.
    Received,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitLinkUpload {
    pub upload_id: Uuid,
    pub name: String,
    pub blocklist: Vec<Hash32>,
    pub client_mtime: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkBatchEntry {
    pub staged_key: Uuid,
    pub name: String,
    pub client_mtime: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitLinkBatch {
    pub commit_id: Uuid,
    pub entries: Vec<LinkBatchEntry>,
}

/// The calls of `UploadService` and `CommitService` for a visitor. The bytes count against the owner's quota and the
/// link's limit; sessions, staged files, commit ids and the limits on parallel work are the link's own.
///
/// No answer names a file, an id in the folder or a content that is known there. The owner's quota, the free-space floor
/// and a full disk are the one `CannotReceive`; an ended link, a gone folder and an inactive owner the one `NotFound`.
#[async_trait]
pub trait LinkUploads: Send + Sync {
    async fn start_upload(
        &self,
        scope: &UploadLinkScope,
        request: StartLinkUpload,
    ) -> Result<LinkUploadOutcome, UploadError>;

    async fn get_upload(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError>;

    async fn put_block(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
        index: u32,
        expected_hash: Hash32,
        body: ByteStream,
        length: u64,
    ) -> Result<BlockAck, UploadError>;

    async fn abort_upload(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
    ) -> Result<(), UploadError>;

    async fn stage_small(
        &self,
        scope: &UploadLinkScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError>;

    async fn commit_upload(
        &self,
        scope: &UploadLinkScope,
        request: CommitLinkUpload,
    ) -> Result<(), CommitServiceError>;

    /// One result per entry, in entry order.
    async fn commit_batch(
        &self,
        scope: &UploadLinkScope,
        request: CommitLinkBatch,
    ) -> Result<Vec<Result<(), EntryError>>, CommitServiceError>;
}
