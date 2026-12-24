//! Version history (ADR-026): the earlier contents of a live file that the retention still keeps, and the way back to
//! one of them.

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;
use crate::sharing::SharedScope;

/// Who asks: the owner of the file, or a member through a share. A member needs the editor role for every call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionCaller {
    Owner(Uuid),
    Member(SharedScope),
}

impl VersionCaller {
    /// The account whose tree holds the file.
    pub fn account(&self) -> Uuid {
        match self {
            VersionCaller::Owner(account) => *account,
            VersionCaller::Member(scope) => scope.owner(),
        }
    }
}

/// One content the file has or had. `author` is the member of a share who saved it, `None` for the
/// owner and for a file received through an upload link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileVersion {
    pub revision_id: Uuid,
    pub size: i64,
    pub created_at: Timestamp,
    /// The instant it may be collected; `None` for the current version.
    pub kept_until: Option<Timestamp>,
    pub author: Option<Uuid>,
    /// Received through an upload link, which may be gone (ADR-027).
    pub upload_link: Option<Uuid>,
}

/// `earlier` is newest first by the time of saving. `next` is the opaque key of the following page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionPage {
    pub current: FileVersion,
    pub earlier: Vec<FileVersion>,
    pub next: Option<String>,
}

#[derive(Debug, Error)]
pub enum VersionError {
    /// No live file, or none the caller may reach; a version that is not one of this file, or is no longer kept.
    #[error("not found")]
    NotFound,
    /// A member who may only view.
    #[error("forbidden")]
    Forbidden,
    /// A `next` key this server did not issue.
    #[error("invalid page key")]
    InvalidCursor,
    /// The version is larger than the current content by more than the owner's quota has left; nothing changed.
    #[error("quota exceeded")]
    QuotaExceeded { limit: i64, used: i64, needed: i64 },
    /// The content was already collected; nothing changed.
    #[error("content gone")]
    ContentGone,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait FileVersions: Send + Sync {
    async fn list_versions(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        after: Option<&str>,
        limit: u32,
    ) -> Result<VersionPage, VersionError>;

    /// One version as `list_versions` shows it: whoever gets it here may read its content.
    async fn get_version(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
    ) -> Result<FileVersion, VersionError>;

    /// Makes the version the current one again, under the same file id. What it replaces joins the history with a full
    /// retention, so a restore can be undone. The current version changes nothing.
    async fn restore_version(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), VersionError>;
}
