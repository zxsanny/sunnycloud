//! The user trash (ADR-008): what an account deleted within the blob retention, restored whole by its owner.

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use super::maintenance::Placement;
use super::model::NodeKind;
use crate::common::Fault;

/// One thing the user deleted: a deleted node whose folder is live or was deleted at another time. What was deleted
/// with a folder is not listed on its own. `size` is a file's current size, `None` for a folder. `vault` marks a
/// vault root; nothing inside a vault is listed (its names are encrypted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    pub node_id: Uuid,
    pub parent_id: Uuid,
    pub kind: NodeKind,
    pub name: String,
    pub size: Option<i64>,
    pub deleted_at: Timestamp,
    /// The last instant a restore is accepted: `deleted_at` plus the retention.
    pub restorable_until: Timestamp,
    pub vault: bool,
}

/// Newest first. `next` is the opaque key of the following page, `None` on the last one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashPage {
    pub items: Vec<TrashItem>,
    pub next: Option<String>,
}

/// Where a restored item came back: its own folder, or the root folder `Restored` when that folder is gone. `name`
/// is a conflict-copy name when its own was taken. `nodes` counts the item and everything deleted with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashRestored {
    pub node_id: Uuid,
    pub parent_id: Uuid,
    pub name: String,
    pub placement: Placement,
    pub nodes: u64,
}

#[derive(Debug, Error)]
pub enum TrashError {
    /// Not a trash item of this account: unknown, live, deleted with a folder, or past the retention.
    #[error("not found")]
    NotFound,
    /// A `next` key this server did not issue.
    #[error("invalid page key")]
    InvalidCursor,
    /// The restored bytes would exceed the account's quota; nothing changed.
    #[error("quota exceeded")]
    QuotaExceeded { limit: i64, used: i64, needed: i64 },
    /// The content of a file in it was already collected; nothing changed.
    #[error("content gone")]
    ContentGone,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait TreeTrash: Send + Sync {
    async fn list_trash(
        &self,
        account: Uuid,
        after: Option<&str>,
        limit: u32,
    ) -> Result<TrashPage, TrashError>;

    /// Brings back the item and everything deleted with it under the same node ids, in one transaction.
    async fn restore_from_trash(
        &self,
        account: Uuid,
        node_id: Uuid,
    ) -> Result<TrashRestored, TrashError>;
}
