use sync_core_proto::{ChangeItem, FileHash};
use uuid::Uuid;

use crate::platform_fs::FileId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryState {
    Synced,
    Dirty,
    DeleteHeld,
    Conflict,
    SkippedPlaceholder,
}

impl EntryState {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Synced => "synced",
            Self::Dirty => "dirty",
            Self::DeleteHeld => "delete_held",
            Self::Conflict => "conflict",
            Self::SkippedPlaceholder => "skipped_placeholder",
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "synced" => Self::Synced,
            "dirty" => Self::Dirty,
            "delete_held" => Self::DeleteHeld,
            "conflict" => Self::Conflict,
            "skipped_placeholder" => Self::SkippedPlaceholder,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    QuotaExceeded,
    SizeTooLarge,
    SessionCapReached,
    NameConflict,
    InvalidName,
    ParentGone,
    /// Any other refusal; the log has its code.
    Refused,
    /// Deleted on the server, but this disk has no trash to move it to, so it stays.
    TrashUnavailable,
}

impl Problem {
    const ALL: [Self; 8] = [
        Self::QuotaExceeded,
        Self::SizeTooLarge,
        Self::SessionCapReached,
        Self::NameConflict,
        Self::InvalidName,
        Self::ParentGone,
        Self::Refused,
        Self::TrashUnavailable,
    ];

    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::QuotaExceeded => "quota_exceeded",
            Self::SizeTooLarge => "size_too_large",
            Self::SessionCapReached => "session_cap_reached",
            Self::NameConflict => "name_conflict",
            Self::InvalidName => "invalid_name",
            Self::ParentGone => "parent_gone",
            Self::Refused => "refused",
            Self::TrashUnavailable => "trash_unavailable",
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairState {
    Active,
    Paused,
    HoldMassDelete,
    RootMissing,
}

impl PairState {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::HoldMassDelete => "hold_mass_delete",
            Self::RootMissing => "root_missing",
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "active" => Self::Active,
            "paused" => Self::Paused,
            "hold_mass_delete" => Self::HoldMassDelete,
            "root_missing" => Self::RootMissing,
            _ => return None,
        })
    }
}

/// What the merge of a pair does with a synced file the server does not list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeKind {
    /// The index cannot tell whether it was deleted there: a first connection, a lost index, a restored server.
    /// Nothing is deleted on either side.
    KeepAll,
    /// It was deleted there, and the feed does not reach back that far (decision D25).
    FollowDeletes,
}

impl MergeKind {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::KeepAll => "keep_all",
            Self::FollowDeletes => "follow_deletes",
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        [Self::KeepAll, Self::FollowDeletes]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// What `add_pair` needs; the pair starts `active` with no hold detail, and owes its first merge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPair {
    pub server_node_id: Uuid,
    pub local_root: String,
    pub rules: String,
    pub root_sentinel: String,
    /// From the probe at `add_pair`; decides how paths of this pair are compared.
    pub case_insensitive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub id: i64,
    pub server_node_id: Uuid,
    pub local_root: String,
    pub rules: String,
    pub root_sentinel: String,
    pub case_insensitive: bool,
    pub state: PairState,
    pub hold_detail: Option<String>,
    /// Until this merge is done nothing is sent or applied.
    pub merge_owed: Option<MergeKind>,
}

/// One local file or directory of a pair. `rel_path` is the path as it is on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub pair_id: i64,
    pub rel_path: String,
    pub node_id: Option<Uuid>,
    pub revision_id: Option<Uuid>,
    pub content_hash: Option<FileHash>,
    pub size: u64,
    pub mtime_ns: i64,
    pub file_id: FileId,
    pub state: EntryState,
    pub settle_until: Option<i64>,
    /// The name on the server, when this disk cannot hold it and the file has an escaped one.
    pub escaped_from: Option<String>,
    /// Names this file in a small-file batch that has no stored result yet.
    pub staged_key: Option<Uuid>,
    /// Why this file is not the same here and on the server, for good. A refused change is tried again when the
    /// file changes and at every rescan.
    pub problem: Option<Problem>,
}

impl Entry {
    /// The name on the server.
    pub fn server_name(&self) -> &str {
        let (_, on_disk) = self
            .rel_path
            .rsplit_once('/')
            .unwrap_or(("", &self.rel_path));
        self.escaped_from.as_deref().unwrap_or(on_disk)
    }
}

/// A feed row that is not applied yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptRow {
    pub item: ChangeItem,
    /// The folder was deleted and came back: what is in it has to be listed again.
    pub relist: bool,
}
