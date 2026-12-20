//! The plan of a Google Drive run and the moves of a run, with no I/O (AZ-4723). The plan is the folder import's
//! (`super::super::plan`), with Google's own test of an unchanged file.

use std::collections::HashMap;

use contracts::{DriveRunAction, DriveRunState, ImportError, ImportPlan, NodeKind, SourceEntry};
use sc_clock::Timestamp;
use uuid::Uuid;

use super::listing::{DriveEntries, DriveFile};
use crate::import::plan::{
    ExistingNode, ExistingTree, Space, plan_with, same_second, same_size_and_time,
};

/// What an earlier run copied of a Drive file: the file it made, and Google's state of the file then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Copied {
    pub node_id: Uuid,
    pub md5: Option<String>,
    pub modified: Timestamp,
    pub drive_size: Option<u64>,
    /// Where the file sat in Drive when it was copied; `None` for a copy made before AZ-4724 kept it.
    pub drive_parent: Option<String>,
    pub drive_name: Option<String>,
}

/// The plan of `listing` against the target, with what earlier runs copied (by Google's file id).
pub(crate) fn plan_drive(
    target: Vec<String>,
    listing: &DriveEntries,
    copied: &HashMap<String, Copied>,
    existing: &ExistingTree,
    space: Space,
) -> Result<ImportPlan, ImportError> {
    let same = |entry: &SourceEntry, node: &ExistingNode| match listing.files.get(&entry.path) {
        Some(file) => same_drive_file(file, copied.get(&file.id), entry, node),
        None => same_size_and_time(entry, node),
    };
    plan_with(target, &listing.entries, existing, space, &same)
}

/// A file an earlier run copied to this node is the same while Google's `md5Checksum` is (binary files), or its
/// modification time and size are (Google types, whose export has no checksum). Any other file at the place: a
/// binary file by size and time, an export by time alone (its size is known only once exported).
pub(crate) fn same_drive_file(
    file: &DriveFile,
    copied: Option<&Copied>,
    entry: &SourceEntry,
    node: &ExistingNode,
) -> bool {
    match (copied, file.export) {
        (Some(copied), _) if copied.node_id == node.id => unchanged(file, copied),
        (_, None) => same_size_and_time(entry, node),
        (_, Some(_)) => same_second(node, file.modified),
    }
}

/// Google's file is as it was when `copied` was made: the same `md5Checksum` (binary files), or the same
/// modification time and size (Google types).
pub(crate) fn unchanged(file: &DriveFile, copied: &Copied) -> bool {
    match file.export {
        None => file.md5.is_some() && copied.md5 == file.md5,
        Some(_) => copied.modified == file.modified && copied.drive_size == file.drive_size,
    }
}

/// The run cannot take `action` in its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotNow;

/// What the person's action makes of the run: its state, and "Keep in sync" when the action sets it (AZ-4724).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Acted {
    pub state: DriveRunState,
    pub keep_in_sync: Option<bool>,
}

/// The run after the person's `action`. `planned` says whether the job has planned the run: a resumed run goes back
/// to the step it was paused in. `can_sync` says whether it holds a change token: only then does `sync_on` bring a
/// done run back to syncing.
pub(crate) fn after_action(
    state: DriveRunState,
    planned: bool,
    can_sync: bool,
    action: DriveRunAction,
) -> Result<Acted, NotNow> {
    use DriveRunAction::{Cancel, Pause, Resume, SyncOff, SyncOn};
    use DriveRunState::{Cancelled, Done, Paused, Planning, Running, Syncing};
    let to = |state| Acted {
        state,
        keep_in_sync: None,
    };
    let keep = |state, keep| Acted {
        state,
        keep_in_sync: Some(keep),
    };
    match (action, state) {
        (Pause, Planning | Running) => Ok(to(Paused)),
        (Resume, Paused) if planned => Ok(to(Running)),
        (Resume, Paused) => Ok(to(Planning)),
        (Cancel, Planning | Running | Paused | Syncing) => Ok(to(Cancelled)),
        (SyncOff, Syncing) => Ok(keep(Done, false)),
        (SyncOff, Planning | Running | Paused) => Ok(keep(state, false)),
        (SyncOn, Planning | Running | Paused | Syncing) => Ok(keep(state, true)),
        (SyncOn, Done) if can_sync => Ok(keep(Syncing, true)),
        _ => Err(NotNow),
    }
}

/// The commit of a planned file landed before a restart: the live file at its place has the planned
/// modification time and is no longer the revision the plan replaces. It is counted, never copied again.
pub(crate) fn landed(
    mtime: Timestamp,
    replaces: Option<Uuid>,
    node: Option<&ExistingNode>,
) -> bool {
    match node {
        Some(node) if node.kind == NodeKind::File && !node.vault => {
            node.revision.is_some() && node.revision != replaces && same_second(node, mtime)
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
