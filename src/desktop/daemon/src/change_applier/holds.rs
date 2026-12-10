use std::collections::BTreeMap;

use sync_core_proto::{ChangeItem, ChangeState, NodeKind};

use super::ApplierSetup;
use super::pass::matches;
use crate::delete_guard::HeldDeletes;
use crate::local_index::{Entry, EntryState, KeptRow};
use crate::pair_worker::{PairServer, Seen, Stop, look, split};
use crate::platform_fs::PlatformFs;

/// Turns the held deletes of a pair back. Only the index changes: a file deleted here becomes a row like one of the
/// feed, so it comes back the way every server change does.
pub(super) fn restore<F: PlatformFs, S: PairServer>(
    setup: &ApplierSetup<F, S>,
    held: &HeldDeletes,
) -> Result<(), Stop> {
    let (index, pair_id) = (&setup.index, setup.pair_id);
    let pair = index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
    let root = setup.fs.open_root(pair.local_root.as_ref())?;
    let _link = setup.link.lock();

    let (mut gone, mut rows, mut back) = (Vec::new(), Vec::new(), Vec::new());
    for entry in with_content(setup, &held.local)? {
        match look(setup.fs.as_ref(), &root, &entry.rel_path) {
            Seen::Gone => {}
            // It is on disk again: not a delete any more.
            Seen::There(stat) if matches(&entry, &stat) => {
                let state = EntryState::Synced;
                back.push(Entry { state, ..entry });
                continue;
            }
            Seen::There(_) | Seen::Unknown => {
                let state = EntryState::Dirty;
                back.push(Entry { state, ..entry });
                continue;
            }
        }
        let (folder, name) = split(&entry.rel_path);
        let parent = match folder {
            "" => Some(pair.server_node_id),
            folder => index.get_entry(pair_id, folder)?.and_then(|e| e.node_id),
        };
        if let Some(node_id) = entry.node_id {
            let is_folder = entry.content_hash.is_none();
            rows.push(KeptRow {
                item: ChangeItem {
                    node_id,
                    parent_id: parent,
                    kind: if is_folder {
                        NodeKind::Folder
                    } else {
                        NodeKind::File
                    },
                    name: name.to_owned(),
                    state: ChangeState::Live,
                    revision_id: entry.revision_id,
                    size: None,
                    content_hash: entry.content_hash,
                    seq: 0,
                },
                relist: false,
            });
        }
        gone.push(entry);
    }
    let remote = with_content(setup, &held.remote)?;
    index.upsert_entries(&back)?;
    Ok(index.restore_held(pair_id, &gone, &rows, &remote)?)
}

/// The entries of `paths` and of everything below them.
fn with_content<F, S>(setup: &ApplierSetup<F, S>, paths: &[String]) -> Result<Vec<Entry>, Stop> {
    let mut entries = BTreeMap::new();
    for path in paths {
        let below = setup.index.entries_under(setup.pair_id, path)?;
        let own = setup.index.get_entry(setup.pair_id, path)?;
        for entry in own.into_iter().chain(below) {
            entries.insert(entry.rel_path.clone(), entry);
        }
    }
    Ok(entries.into_values().collect())
}
