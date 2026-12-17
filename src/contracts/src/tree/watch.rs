//! What the page of an open shared folder is told while it is open (contract `user_shares.md`, Live updates).

use std::collections::HashMap;

use sc_ids::FileHash;
use thiserror::Error;
use uuid::Uuid;

use super::model::NodeView;
use super::service::TreeReaderError;
use crate::common::Fault;
use crate::feed::Seq;

/// What the page of a member holds of its open folder. The caller of `SharedTree::folder_changes` keeps it between
/// two calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderWatch {
    pub folder_id: Uuid,
    /// The changes of the owner up to this one are known.
    pub seq: Seq,
    /// The live items of the folder, a file with its content hash.
    pub items: HashMap<Uuid, Option<FileHash>>,
}

impl FolderWatch {
    /// Whether a file with this content is in the folder.
    pub fn holds(&self, content: FileHash) -> bool {
        self.items.values().any(|hash| *hash == Some(content))
    }
}

/// What happened in an open folder since the last call, or the first part of it. An item is in one of the two lists at
/// most.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderChanges {
    /// Items that are not in the folder any more: deleted, moved or made a vault, which is not told. An item that the
    /// page did not hold is here only when it was deleted in this folder.
    pub gone: Vec<(Uuid, Seq)>,
    /// Items of the folder that are new, renamed, moved in or have new content, in feed order.
    pub here: Vec<NodeView>,
    /// More changes may wait: call again at once.
    pub more: bool,
}

#[derive(Debug, Error)]
pub enum FolderWatchError {
    /// Not a live folder in the reach of the share. One answer for every reason.
    #[error("not found")]
    NotFound,
    /// The folder has more items than the server remembers for one page.
    #[error("too many items")]
    TooLarge,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

impl From<TreeReaderError> for FolderWatchError {
    fn from(error: TreeReaderError) -> Self {
        match error {
            TreeReaderError::NotFound | TreeReaderError::NotAFolder => Self::NotFound,
            TreeReaderError::Unexpected(fault) => Self::Unexpected(fault),
            other @ (TreeReaderError::InvalidCursor | TreeReaderError::BatchTooLarge) => {
                Self::Unexpected(Box::new(other))
            }
        }
    }
}
