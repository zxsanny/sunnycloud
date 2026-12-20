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
        (Some(copied), None) if copied.node_id == node.id => {
            file.md5.is_some() && copied.md5 == file.md5
        }
        (Some(copied), Some(_)) if copied.node_id == node.id => {
            copied.modified == file.modified && copied.drive_size == file.drive_size
        }
        (_, None) => same_size_and_time(entry, node),
        (_, Some(_)) => same_second(node, file.modified),
    }
}

/// The run cannot take `action` in its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotNow;

/// The state after the person's `action`. `planned` says whether the job has planned the run: a resumed run goes
/// back to the step it was paused in.
pub(crate) fn after_action(
    state: DriveRunState,
    planned: bool,
    action: DriveRunAction,
) -> Result<DriveRunState, NotNow> {
    use DriveRunState::{Cancelled, Paused, Planning, Running};
    match (action, state) {
        (DriveRunAction::Pause, Planning | Running) => Ok(Paused),
        (DriveRunAction::Resume, Paused) if planned => Ok(Running),
        (DriveRunAction::Resume, Paused) => Ok(Planning),
        (DriveRunAction::Cancel, Planning | Running | Paused) => Ok(Cancelled),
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
