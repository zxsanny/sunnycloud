//! What "Keep in sync" does with Drive's change list (AZ-4724, contract `google_drive_import.md` rule 8, decisions
//! D10-D13), with no I/O. The run's folder map holds every Drive folder of its last plan; a folder is inside when it
//! has a folder here and its parents lead to a root (a chosen folder, the Drive's root, a top folder shared with the
//! person). Inside, a new file is copied, a changed one becomes a new revision, a file or folder Drive moved or
//! renamed is moved or renamed here; what is gone or moved out stays here. A folder not seen before that appears
//! inside is created here and the run is planned again, which copies what it holds: a folder moved in brings no
//! changes of its own.

use std::collections::{HashMap, HashSet};

use contracts::{NodeKind, SourcePath};
use sc_names::validate_name;
use uuid::Uuid;

use super::changes::DriveChange;
use super::listing::{DriveEntries, DriveFile, FOLDER, Kind, kind};
use super::plan::{Copied, unchanged};
use crate::import::plan::{ExistingTree, existing_child};

/// A folder of the run's folder map: where it is in Drive (a root has no parent) and its folder here, which a folder
/// the plan skipped (a vault, a file in its place, a refused name) has not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MapFolder {
    pub node: Option<Uuid>,
    pub parent: Option<String>,
    pub name: String,
}

/// Where a Drive item is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DrivePlace {
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
}

/// The node to move into the folder here of the Drive folder `to` (`None`: renamed where it is), as `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Move {
    pub node: Uuid,
    pub to: Option<String>,
    pub name: String,
}

/// A file to copy into the folder here of the Drive folder `folder`, as `name`; `path` is what the person reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyncCopy {
    pub folder: String,
    pub name: String,
    pub path: SourcePath,
    pub size: u64,
    pub file: DriveFile,
}

/// The steps of one change list.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SyncPlan {
    /// Folders new to the run, each after its parent: created here.
    pub new_folders: Vec<DrivePlace>,
    /// Folders of the map whose Drive place changed, inside or not.
    pub folder_places: Vec<DrivePlace>,
    /// Copied files whose Drive place changed.
    pub file_places: Vec<DrivePlace>,
    pub moves: Vec<Move>,
    /// Empty when the run is planned again: the plan copies them.
    pub copies: Vec<SyncCopy>,
    /// A folder not seen before appeared inside.
    pub replan: bool,
}

struct Place {
    parent: Option<String>,
    name: String,
    here: bool,
}

/// The steps of `changes` against the run's folder map and what was copied (by Google's file id).
pub(crate) fn sync_steps(
    changes: &[DriveChange],
    map: &HashMap<String, MapFolder>,
    copies: &HashMap<String, Copied>,
) -> SyncPlan {
    let changes = latest(changes);
    let mut places: HashMap<String, Place> = map
        .iter()
        .map(|(id, folder)| {
            let place = Place {
                parent: folder.parent.clone(),
                name: folder.name.clone(),
                here: folder.node.is_some(),
            };
            (id.clone(), place)
        })
        .collect();
    let mut plan = SyncPlan::default();
    let mut moved = Vec::new();
    let mut unknown = Vec::new();
    let folders = changes.iter().filter_map(|change| match change {
        DriveChange::Now(item) if item.mime_type == FOLDER => Some(item),
        _ => None,
    });
    for item in folders {
        let Some(known) = map.get(&item.id) else {
            unknown.push(item);
            continue;
        };
        // A root stays a root wherever Drive puts it; the Drive's root (the target itself, no name) is never renamed;
        // a folder whose parent the person can no longer see is gone for them, and stays here as it is.
        let parent = match (&known.parent, &item.parent) {
            (None, _) if known.name.is_empty() => continue,
            (None, _) => None,
            (Some(_), Some(parent)) => Some(parent.clone()),
            (Some(_), None) => continue,
        };
        let name = item.name.clone();
        if known.parent == parent && known.name == name {
            continue;
        }
        if let Some(place) = places.get_mut(&item.id) {
            place.parent.clone_from(&parent);
            place.name.clone_from(&name);
        }
        plan.folder_places.push(DrivePlace {
            id: item.id.clone(),
            parent,
            name,
        });
        if let Some(node) = known.node {
            moved.push((item, node));
        }
    }
    // A new folder inside a new folder comes in once its parent has.
    loop {
        let before = unknown.len();
        unknown.retain(|item| {
            if !inside(&places, item.parent.as_deref()) {
                return true;
            }
            plan.replan = true;
            if validate_name(&item.name).is_ok() {
                let place = Place {
                    parent: item.parent.clone(),
                    name: item.name.clone(),
                    here: true,
                };
                places.insert(item.id.clone(), place);
                plan.new_folders.push(DrivePlace {
                    id: item.id.clone(),
                    parent: item.parent.clone(),
                    name: item.name.clone(),
                });
            }
            false
        });
        if unknown.len() == before {
            break;
        }
    }
    for (item, node) in moved {
        let to = places.get(&item.id).and_then(|place| place.parent.clone());
        // A root is renamed in place; a folder moved out stays here as it is.
        if to.is_none() || inside(&places, to.as_deref()) {
            plan.moves.push(Move {
                node,
                to,
                name: item.name.clone(),
            });
        }
    }
    for change in &changes {
        if let DriveChange::Now(item) = change
            && let Kind::File(export) = kind(item)
            && let Some(parent) = item.parent.as_deref()
            && inside(&places, Some(parent))
        {
            let name =
                export.map_or_else(|| item.name.clone(), |export| export.file_name(&item.name));
            let file = DriveFile {
                id: item.id.clone(),
                export,
                md5: item.md5.clone(),
                drive_size: item.size,
                modified: item.modified,
                parent: item.parent.clone(),
                name: item.name.clone(),
            };
            if let Some(copied) = copies.get(&item.id) {
                let recorded = (copied.drive_parent.as_deref(), copied.drive_name.as_deref());
                if recorded.0.is_some() && recorded != (Some(parent), Some(item.name.as_str())) {
                    plan.moves.push(Move {
                        node: copied.node_id,
                        to: Some(parent.to_owned()),
                        name: name.clone(),
                    });
                    plan.file_places.push(DrivePlace {
                        id: item.id.clone(),
                        parent: item.parent.clone(),
                        name: item.name.clone(),
                    });
                }
                if unchanged(&file, copied) {
                    continue;
                }
            }
            plan.copies.push(SyncCopy {
                folder: parent.to_owned(),
                path: path_of(&places, parent, &name),
                name,
                size: item.size.unwrap_or(0),
                file,
            });
        }
    }
    if plan.replan {
        plan.copies.clear();
    }
    plan
}

/// The Drive id of the item a change is about.
pub(super) fn change_id(change: &DriveChange) -> &str {
    match change {
        DriveChange::Gone(id) => id,
        DriveChange::Now(item) => &item.id,
    }
}

/// The last change of each item: it says how the item is now.
fn latest(changes: &[DriveChange]) -> Vec<&DriveChange> {
    let last: HashMap<&str, usize> = changes
        .iter()
        .enumerate()
        .map(|(index, change)| (change_id(change), index))
        .collect();
    changes
        .iter()
        .enumerate()
        .filter(|(index, change)| last.get(change_id(change)) == Some(index))
        .map(|(_, change)| change)
        .collect()
}

/// The Drive folder `folder` has a folder here and its parents lead to a root.
fn inside(places: &HashMap<String, Place>, folder: Option<&str>) -> bool {
    let mut seen = HashSet::new();
    let mut at = folder;
    while let Some(id) = at {
        let Some(place) = places.get(id) else {
            return false;
        };
        if !place.here || !seen.insert(id) {
            return false;
        }
        match place.parent.as_deref() {
            None => return true,
            Some(parent) => at = Some(parent),
        }
    }
    false
}

/// The names from the root down to `name` in `folder`, the Drive's root (no name) left out.
fn path_of(places: &HashMap<String, Place>, folder: &str, name: &str) -> SourcePath {
    let mut names = vec![name.to_owned()];
    let mut seen = HashSet::new();
    let mut at = Some(folder);
    while let Some(id) = at {
        let Some(place) = places.get(id).filter(|_| seen.insert(id)) else {
            break;
        };
        if !place.name.is_empty() {
            names.push(place.name.clone());
        }
        at = place.parent.as_deref();
    }
    names.reverse();
    names
}

/// The run's folder map after a plan: every Drive folder of `listing`, with its folder here when the plan keeps one
/// (`ids`: created or found by `prepare`; else a folder already in the target's tree). One the plan skipped stays in
/// the map without a folder, so a change of it is not taken for a new folder.
pub(crate) fn folder_map(
    listing: &DriveEntries,
    existing: &ExistingTree,
    ids: &HashMap<SourcePath, Uuid>,
    skipped: &HashSet<&SourcePath>,
) -> Vec<(String, MapFolder)> {
    listing
        .folders
        .iter()
        .map(|folder| {
            let found = || {
                let (name, parent) = folder.path.split_last()?;
                let node = existing_child(existing.listings.get(parent)?, name)?;
                (node.kind == NodeKind::Folder && !node.vault).then_some(node.id)
            };
            let node = if skipped.contains(&folder.path) {
                None
            } else {
                ids.get(&folder.path).copied().or_else(found)
            };
            let row = MapFolder {
                node,
                parent: folder.parent.clone(),
                name: folder.name.clone(),
            };
            (folder.id.clone(), row)
        })
        .collect()
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
