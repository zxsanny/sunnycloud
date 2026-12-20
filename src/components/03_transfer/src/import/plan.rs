//! The plan of a folder import (AZ-4718), with no I/O: what each source entry becomes against the person's tree,
//! and the space check. `PgFolderImport` reads the tree into an [`ExistingTree`] and calls [`plan_import`].

use std::collections::{HashMap, HashSet};

use contracts::{
    ExistingFile, ImportError, ImportPlan, NodeKind, NodeView, PlannedFile, SkipReason, Skipped,
    SourceEntry, SourceKind, SourcePath,
};
use sc_clock::Timestamp;
use sc_names::{NameKey, name_key, validate_name};
use uuid::Uuid;

const MICROS_PER_SECOND: i64 = 1_000_000;

/// A live node of the person's tree, as far as the plan needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExistingNode {
    pub id: Uuid,
    pub kind: NodeKind,
    pub size: Option<i64>,
    pub mtime: Option<Timestamp>,
    pub revision: Option<Uuid>,
    pub vault: bool,
}

impl From<&NodeView> for ExistingNode {
    fn from(view: &NodeView) -> Self {
        ExistingNode {
            id: view.id,
            kind: view.kind,
            size: view.size,
            mtime: view.client_mtime,
            revision: view.current_revision_id,
            vault: view.vault,
        }
    }
}

/// The live children of one existing folder, by the tree's name key.
pub(crate) type Listing = HashMap<NameKey, ExistingNode>;

/// The listings of the existing folders the source reaches, keyed by the source path of the folder (the target
/// itself is the empty path). A folder with no listing is new.
#[derive(Debug, Default)]
pub(crate) struct ExistingTree {
    pub listings: HashMap<SourcePath, Listing>,
}

/// The person's space: their effective limit and what they use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Space {
    pub limit: i64,
    pub used: i64,
}

/// The existing node a source name meets in `listing`, by the tree's name key; `None` for a name the tree refuses.
pub(crate) fn existing_child<'a>(listing: &'a Listing, name: &str) -> Option<&'a ExistingNode> {
    let valid = validate_name(name).ok()?;
    listing.get(&name_key(&valid))
}

/// Refuses a target whose existing part is in a vault or holds a file. `found` are the target's levels that exist,
/// from the top; the rest is created.
pub(crate) fn check_target(target: &str, found: &[ExistingNode]) -> Result<(), ImportError> {
    for node in found {
        if node.vault {
            return Err(ImportError::TargetInVault(target.to_owned()));
        }
        if node.kind == NodeKind::File {
            return Err(ImportError::TargetNotAFolder(target.to_owned()));
        }
    }
    Ok(())
}

/// Whether a source file is the same as the existing file at its place: then it is already there.
pub(crate) type SameFile<'a> = &'a (dyn Fn(&SourceEntry, &ExistingNode) -> bool + Sync);

/// The plan of a folder import, a file being the same as the one at its place by size and modification time.
pub(crate) fn plan_import(
    target: Vec<String>,
    entries: &[SourceEntry],
    existing: &ExistingTree,
    space: Space,
) -> Result<ImportPlan, ImportError> {
    plan_with(target, entries, existing, space, &same_size_and_time)
}

/// The plan with the source's own test of an unchanged file (the Google Drive import compares Google's checksum).
pub(crate) fn plan_with(
    target: Vec<String>,
    entries: &[SourceEntry],
    existing: &ExistingTree,
    space: Space,
    same: SameFile<'_>,
) -> Result<ImportPlan, ImportError> {
    let mut planner = Planner {
        existing,
        same,
        plan: ImportPlan {
            target,
            folders: Vec::new(),
            files: Vec::new(),
            already_there: 0,
            skipped: Vec::new(),
            new_bytes: 0,
        },
        skipped_folders: HashSet::new(),
        seen: HashMap::new(),
    };
    for entry in entries {
        planner.add(entry);
    }
    let plan = planner.plan;
    let free = u64::try_from(space.limit.saturating_sub(space.used)).unwrap_or(0);
    if plan.new_bytes > free {
        return Err(ImportError::NoSpace {
            needed: plan.new_bytes,
            free,
        });
    }
    Ok(plan)
}

struct Planner<'a> {
    existing: &'a ExistingTree,
    same: SameFile<'a>,
    plan: ImportPlan,
    /// Source folders not imported: everything under them is skipped too.
    skipped_folders: HashSet<SourcePath>,
    /// Per source folder, the names taken so far by the tree's name key, with the first spelling.
    seen: HashMap<SourcePath, HashMap<NameKey, String>>,
}

impl Planner<'_> {
    fn add(&mut self, entry: &SourceEntry) {
        let Some((name, parent)) = entry.path.split_last() else {
            return;
        };
        let is_folder = entry.kind == SourceKind::Folder;
        if self.skipped_folders.contains(parent) {
            self.skip(entry, is_folder, SkipReason::UnderSkippedFolder);
            return;
        }
        let size_and_time = match &entry.kind {
            SourceKind::Link => return self.skip(entry, false, SkipReason::Link),
            SourceKind::Unreadable { reason } => {
                return self.skip(entry, true, SkipReason::Unreadable(reason.clone()));
            }
            SourceKind::Folder => None,
            SourceKind::File { size, mtime } => Some((*size, *mtime)),
        };
        let key = match validate_name(name) {
            Ok(valid) => name_key(&valid),
            Err(error) => {
                return self.skip(entry, is_folder, SkipReason::RefusedName(error.to_string()));
            }
        };
        let names = self.seen.entry(parent.to_vec()).or_default();
        if let Some(first) = names.get(&key) {
            let reason = SkipReason::SameNameAs(first.clone());
            return self.skip(entry, is_folder, reason);
        }
        names.insert(key.clone(), name.clone());
        let found = self
            .existing
            .listings
            .get(parent)
            .and_then(|listing| listing.get(&key))
            .cloned();
        match size_and_time {
            None => self.add_folder(entry, found),
            Some((size, mtime)) => self.add_file(entry, size, mtime, found),
        }
    }

    fn add_folder(&mut self, entry: &SourceEntry, found: Option<ExistingNode>) {
        match found {
            None => self.plan.folders.push(entry.path.clone()),
            Some(node) if node.vault => self.skip(entry, true, SkipReason::InVault),
            Some(node) if node.kind == NodeKind::File => {
                self.skip(entry, true, SkipReason::FileInTheWay);
            }
            Some(_) => {}
        }
    }

    fn add_file(
        &mut self,
        entry: &SourceEntry,
        size: u64,
        mtime: Timestamp,
        found: Option<ExistingNode>,
    ) {
        let existing = match found {
            None => None,
            Some(node) if node.vault => return self.skip(entry, false, SkipReason::InVault),
            Some(node) if node.kind == NodeKind::Folder => {
                return self.skip(entry, false, SkipReason::FolderInTheWay);
            }
            Some(node) if (self.same)(entry, &node) => {
                self.plan.already_there += 1;
                return;
            }
            Some(node) => node.revision.map(|revision_id| ExistingFile {
                node_id: node.id,
                revision_id,
            }),
        };
        self.plan.new_bytes = self.plan.new_bytes.saturating_add(size);
        self.plan.files.push(PlannedFile {
            path: entry.path.clone(),
            size,
            mtime,
            existing,
        });
    }

    fn skip(&mut self, entry: &SourceEntry, is_folder: bool, reason: SkipReason) {
        if is_folder {
            self.skipped_folders.insert(entry.path.clone());
        }
        self.plan.skipped.push(Skipped {
            path: entry.path.clone(),
            reason,
        });
    }
}

/// The same size, and the same modification time to the second (sources and the tree keep different precision).
pub(crate) fn same_size_and_time(entry: &SourceEntry, node: &ExistingNode) -> bool {
    let SourceKind::File { size, mtime } = entry.kind else {
        return false;
    };
    let same_size = node.size.and_then(|bytes| u64::try_from(bytes).ok()) == Some(size);
    same_size && same_second(node, mtime)
}

/// The existing file's modification time is `mtime` to the second.
pub(crate) fn same_second(node: &ExistingNode, mtime: Timestamp) -> bool {
    node.mtime.map(second) == Some(second(mtime))
}

fn second(at: Timestamp) -> i64 {
    at.as_unix_micros().div_euclid(MICROS_PER_SECOND)
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
