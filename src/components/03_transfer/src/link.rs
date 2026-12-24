//! `LinkUploads` (ADR-027): the uploads and commits of [`PgUploadService`] for a visitor of an upload link, run with
//! [`Access::Link`]. Every file is a new one in the link's folder, and no answer says more than that it was received.

use std::sync::Arc;

use contracts::{
    BatchCommit, BatchEntry, BatchEntryResult, Begin, BlockAck, ByteStream, CommitEffect,
    CommitLinkBatch, CommitLinkUpload, CommitServiceError, CommitUpload, EffectError, EntryError,
    EntryOutcome, Fault, LinkUploadOutcome, LinkUploads, PublishedEntry, ReceivedFile, Staged,
    StartLinkUpload, StartUpload, StartUploadOutcome, UploadError, UploadLinkError,
    UploadLinkGuard, UploadLinkScope, UploadLinkSessions, UploadState, async_trait,
};
use sc_clock::Timestamp;
use sc_db::DbTx;
use sc_error::ErrorCode;
use sc_ids::Hash32;
use sc_observability::log_error;
use uuid::Uuid;

use crate::access::Access;
use crate::link_repo;
use crate::upload::{PgUploadService, unexpected};

pub struct PgLinkUploads {
    uploads: Arc<PgUploadService>,
    guard: Arc<dyn UploadLinkGuard>,
}

impl PgLinkUploads {
    pub fn new(uploads: Arc<PgUploadService>, guard: Arc<dyn UploadLinkGuard>) -> Self {
        PgLinkUploads { uploads, guard }
    }

    fn access<'a>(&'a self, scope: &'a UploadLinkScope) -> Access<'a> {
        Access::Link {
            scope,
            guard: &self.guard,
        }
    }
}

#[async_trait]
impl LinkUploads for PgLinkUploads {
    async fn start_upload(
        &self,
        scope: &UploadLinkScope,
        request: StartLinkUpload,
    ) -> Result<LinkUploadOutcome, UploadError> {
        let request = StartUpload {
            parent_id: scope.folder,
            name: request.name,
            declared_size: request.declared_size,
            client_key: request.client_key,
            content_hash: None,
            base_revision: None,
            client_meta: None,
        };
        let started = self
            .uploads
            .start_upload_as(self.access(scope), request)
            .await
            .map_err(upload_error)?;
        Ok(match started {
            StartUploadOutcome::Started(started) => LinkUploadOutcome::Started(started),
            StartUploadOutcome::NothingToSend { .. } => LinkUploadOutcome::Received,
        })
    }

    async fn get_upload(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
    ) -> Result<UploadState, UploadError> {
        self.uploads
            .get_upload_of(self.access(scope).sender(), upload_id)
            .await
            .map_err(upload_error)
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
        self.uploads
            .put_block_as(
                self.access(scope),
                upload_id,
                index,
                expected_hash,
                body,
                length,
            )
            .await
            .map_err(upload_error)
    }

    async fn abort_upload(
        &self,
        scope: &UploadLinkScope,
        upload_id: Uuid,
    ) -> Result<(), UploadError> {
        self.uploads
            .abort_upload_as(self.access(scope), upload_id)
            .await
            .map_err(upload_error)
    }

    async fn stage_small(
        &self,
        scope: &UploadLinkScope,
        staged_key: Uuid,
        expected_hash: Option<Hash32>,
        body: ByteStream,
        length: u64,
    ) -> Result<Staged, UploadError> {
        self.uploads
            .stage_small_as(self.access(scope), staged_key, expected_hash, body, length)
            .await
            .map_err(upload_error)
    }

    async fn commit_upload(
        &self,
        scope: &UploadLinkScope,
        request: CommitLinkUpload,
    ) -> Result<(), CommitServiceError> {
        let request = CommitUpload {
            upload_id: request.upload_id,
            parent_id: scope.folder,
            name: request.name,
            base_revision: None,
            blocklist: request.blocklist,
            client_mtime: request.client_mtime,
            client_meta: None,
            import_hint: false,
        };
        self.uploads
            .commit_upload_as(self.access(scope), "", request)
            .await
            .map(|_| ())
            .map_err(commit_error)
    }

    async fn commit_batch(
        &self,
        scope: &UploadLinkScope,
        request: CommitLinkBatch,
    ) -> Result<Vec<Result<(), EntryError>>, CommitServiceError> {
        let entries = request
            .entries
            .into_iter()
            .map(|entry| BatchEntry {
                staged_key: entry.staged_key,
                parent_id: scope.folder,
                name: entry.name,
                base_revision: None,
                client_mtime: entry.client_mtime,
                client_meta: None,
                import_hint: false,
            })
            .collect();
        let request = BatchCommit {
            commit_id: request.commit_id,
            entries,
        };
        let result = self
            .uploads
            .commit_batch_as(self.access(scope), "", request)
            .await
            .map_err(commit_error)?;
        Ok(result
            .per_entry
            .into_iter()
            .map(|entry| match entry {
                BatchEntryResult::Committed(_) => Ok(()),
                BatchEntryResult::Failed(error) => Err(entry_error(error)),
            })
            .collect())
    }
}

impl PgUploadService {
    /// Whether an upload link takes `size` more bytes, its unfinished uploads counted. After [`Self::admit`], in the
    /// transaction that reserves them.
    pub(crate) async fn link_room(
        &self,
        tx: &mut DbTx,
        access: Access<'_>,
        size: i64,
    ) -> Result<(), UploadError> {
        let Access::Link { scope, guard } = access else {
            return Ok(());
        };
        let open = link_repo::open_of(tx, scope.owner, scope.link_id)
            .await
            .map_err(unexpected)?;
        guard
            .check_room(tx, scope, open, size)
            .await
            .map_err(link_error)
    }
}

/// What a visitor is told: nothing about the owner's quota, disk or account, or about the folder.
fn upload_error(error: UploadError) -> UploadError {
    match error {
        UploadError::QuotaExceeded | UploadError::FreeSpaceFloor | UploadError::StorageFull => {
            UploadError::CannotReceive
        }
        UploadError::AccountNotActive
        | UploadError::ParentNotFound
        | UploadError::NotAFolder
        | UploadError::Forbidden
        | UploadError::VaultFileTooLarge
        | UploadError::VaultEntryNotEncrypted => UploadError::NotFound,
        // An upload under this key that is not the sender's own file: a new key starts anew.
        UploadError::ClientKeyMismatch => UploadError::UploadNotFound,
        other => other,
    }
}

fn commit_error(error: CommitServiceError) -> CommitServiceError {
    match error {
        CommitServiceError::AccountNotActive
        | CommitServiceError::ParentGone
        | CommitServiceError::ParentNotFound
        | CommitServiceError::NotAFolder
        | CommitServiceError::Forbidden
        | CommitServiceError::VaultFileTooLarge
        | CommitServiceError::VaultEntryNotEncrypted => CommitServiceError::NotFound,
        other => other,
    }
}

/// The folder went away between the check of the link and the commit: the staged file is of no use any more.
fn entry_error(error: EntryError) -> EntryError {
    match error {
        EntryError::ParentGone
        | EntryError::ParentNotFound
        | EntryError::NotAFolder
        | EntryError::VaultEntryNotEncrypted => EntryError::UploadNotFound,
        other => other,
    }
}

/// The first effect of a visitor's commit: holds the link in 02's transaction before anything else is read, and counts
/// each file for good.
pub(crate) struct LinkCommitEffect {
    pub scope: UploadLinkScope,
    pub guard: Arc<dyn UploadLinkGuard>,
}

/// The effect failure that a commit answers as `NotFound`.
pub(crate) const LINK_ENDED: ErrorCode = ErrorCode::NotFound;

#[async_trait]
impl CommitEffect for LinkCommitEffect {
    async fn on_begin(&self, tx: &mut DbTx) -> Result<Begin, EffectError> {
        match self.guard.hold(tx, &self.scope).await {
            Ok(()) => Ok(Begin::Proceed),
            Err(error) => Err(EffectError::Batch(self.code(error))),
        }
    }

    async fn on_entry(&self, tx: &mut DbTx, entry: &PublishedEntry) -> Result<(), EffectError> {
        if entry.vault {
            return Err(EffectError::Batch(LINK_ENDED));
        }
        let file = ReceivedFile {
            node_id: entry.node_id,
            revision_id: entry.revision_id,
            size: entry.size,
        };
        self.guard
            .received(tx, &self.scope, file)
            .await
            .map_err(|error| EffectError::Batch(self.code(error)))
    }

    async fn on_batch(
        &self,
        _tx: &mut DbTx,
        _outcomes: &[EntryOutcome],
    ) -> Result<(), EffectError> {
        Ok(())
    }
}

impl LinkCommitEffect {
    fn code(&self, error: UploadLinkError) -> ErrorCode {
        match error {
            UploadLinkError::Ended => LINK_ENDED,
            UploadLinkError::Full => ErrorCode::UploadLinkFull,
            UploadLinkError::Unexpected(fault) => {
                log_error!(
                    "commit through an upload link failed",
                    account_id = self.scope.owner,
                    err = fault.as_ref()
                );
                ErrorCode::Internal
            }
        }
    }
}

pub(crate) fn link_error(error: UploadLinkError) -> UploadError {
    match error {
        UploadLinkError::Ended => UploadError::NotFound,
        UploadLinkError::Full => UploadError::LinkFull,
        UploadLinkError::Unexpected(fault) => UploadError::Unexpected(fault),
    }
}

/// The unfinished uploads of links, without the upload service: 06 ends them in the transaction of a revoke.
#[derive(Debug, Clone, Copy, Default)]
pub struct PgUploadLinkSessions;

#[async_trait]
impl UploadLinkSessions for PgUploadLinkSessions {
    async fn end(
        &self,
        tx: &mut DbTx,
        owner: Uuid,
        link_id: Uuid,
        now: Timestamp,
    ) -> Result<(), Fault> {
        link_repo::expire_open_of(tx, owner, link_id, now)
            .await
            .map_err(|error| Box::new(error) as Fault)
    }
}
