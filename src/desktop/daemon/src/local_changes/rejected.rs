//! Names that are fine on this disk and that no server accepts: control and bidi characters, and more than 255
//! bytes. The index does not hold them either, so they are only listed, until they get another name.

use std::collections::BTreeSet;
use std::sync::Arc;

use sc_names::validate_name;

use super::rules::Rules;
use crate::platform_fs::{EntryKind, PlatformFs};

/// The file or folder on the way to `path` that has such a name.
pub(super) fn rejected_part(path: &str) -> Option<&str> {
    let mut start = 0;
    for name in path.split('/') {
        let end = start + name.len();
        if validate_name(name).is_err() {
            return Some(&path[..end]);
        }
        start = end + 1;
    }
    None
}

/// The paths that can be synced, and what is rejected in the others.
pub(super) fn split_off(paths: Vec<String>) -> (Vec<String>, BTreeSet<String>) {
    let mut rejected = BTreeSet::new();
    let mut fine = Vec::with_capacity(paths.len());
    for path in paths {
        match rejected_part(&path) {
            Some(part) => {
                rejected.insert(part.to_owned());
            }
            None => fine.push(path),
        }
    }
    (fine, rejected)
}

/// Which of `paths` are on disk and not excluded. The file layer does not open such names, so the listing of their
/// folder tells.
pub(super) fn are_there<F: PlatformFs>(
    fs: &F,
    root: &F::Dir,
    rules: &Rules,
    paths: BTreeSet<String>,
) -> Vec<(String, bool)> {
    let is_there = |path: &str| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let listing = fs.walk_folder(root, folder);
        let entries = match listing {
            Ok(listing) => listing.entries,
            Err(error) => {
                tracing::debug!(%error, "the folder of a rejected name cannot be listed");
                return false;
            }
        };
        let found = entries.into_iter().find(|entry| entry.name == name);
        found.is_some_and(|entry| !rules.excludes(path, entry.stat.kind == EntryKind::Dir))
    };
    paths
        .into_iter()
        .map(|path| {
            let is_there = is_there(&path);
            (path, is_there)
        })
        .collect()
}

/// Lists what is there and forgets what is not. Whether that changed anything.
pub(super) fn update(rejected: &mut Arc<BTreeSet<String>>, looked: Vec<(String, bool)>) -> bool {
    let mut is_new = false;
    for (path, is_there) in looked {
        if rejected.contains(&path) != is_there {
            let rejected = Arc::make_mut(rejected);
            is_new |= if is_there {
                rejected.insert(path)
            } else {
                rejected.remove(&path)
            };
        }
    }
    is_new
}
