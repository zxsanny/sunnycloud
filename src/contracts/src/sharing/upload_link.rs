//! Ports of the upload links (ADR-027): what 06 tells 03 about a link, and what 06 asks of 03 when it ends one.

use std::net::IpAddr;

use async_trait::async_trait;
use sc_clock::Timestamp;
use sc_db::DbTx;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// A visitor at a live upload link: which folder of whom the files go to. 06 builds one per request, after it has read
/// the link, its folder and the password grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadLinkScope {
    pub link_id: Uuid,
    pub owner: Uuid,
    pub folder: Uuid,
    /// Fixed when the link was made.
    pub expires_at: Timestamp,
    pub client_ip: IpAddr,
}

/// The unfinished uploads of one link: the bytes they hold reserved and how many there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenUploads {
    pub bytes: i64,
    pub files: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivedFile {
    pub node_id: Uuid,
    pub revision_id: Uuid,
    pub size: i64,
}

#[derive(Debug, Error)]
pub enum UploadLinkError {
    /// The link was revoked or has expired after its scope was opened.
    #[error("upload link ended")]
    Ended,
    /// The link takes no more bytes or no more files.
    #[error("upload link full")]
    Full,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// A link inside the transaction of a write, which runs in the owner's scope.
#[async_trait]
pub trait UploadLinkGuard: Send + Sync {
    /// Takes the owner's account lock until the transaction ends, then reads the link as it is now. A revoke takes the
    /// same lock, so after it no write of the link commits.
    async fn hold(&self, tx: &mut DbTx, scope: &UploadLinkScope) -> Result<(), UploadLinkError>;

    /// Whether `size` more bytes fit beside what was received and what `open` holds. Only under [`Self::hold`], so two
    /// uploads that start together cannot both take the last place.
    async fn check_room(
        &self,
        tx: &mut DbTx,
        scope: &UploadLinkScope,
        open: OpenUploads,
        size: i64,
    ) -> Result<(), UploadLinkError>;

    /// Counts a file for good and writes its audit event. Only under [`Self::hold`].
    async fn received(
        &self,
        tx: &mut DbTx,
        scope: &UploadLinkScope,
        file: ReceivedFile,
    ) -> Result<(), UploadLinkError>;
}

/// 03's unfinished uploads, for the revoke of a link.
#[async_trait]
pub trait UploadLinkSessions: Send + Sync {
    /// Lets the link's unfinished uploads expire at `now`; the reaper then frees their space.
    async fn end(
        &self,
        tx: &mut DbTx,
        owner: Uuid,
        link_id: Uuid,
        now: Timestamp,
    ) -> Result<(), Fault>;
}
