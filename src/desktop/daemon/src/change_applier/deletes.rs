//! What the server does not have in this pair any more goes to the trash, after the delete guard saw all of it.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use uuid::Uuid;

use super::pass::{Pass, Why};
use crate::delete_guard::{DeleteBatch, GuardError, Verdict};
use crate::local_changes::FINDER_SETTINGS;
use crate::local_index::{Entry, EntryState, Problem};
use crate::pair_worker::{PairServer, Stop};
use crate::platform_fs::{EntryKind, FsError, PlatformFs};

/// The deletes of one run.
#[derive(Default)]
struct Leaving {
    entries: BTreeMap<String, Entry>,
    /// What cannot go now although it should: a change that is being sent, a lock, a move that waits. The folders
    /// above wait with it.
    stuck: BTreeSet<String>,
}

impl Leaving {
    fn is_stuck(&self, folder: &str) -> bool {
        let below = format!("{folder}/");
        let next = self.stuck.range(below.clone()..).next();
        self.stuck.contains(folder) || next.is_some_and(|path| path.starts_with(&below))
    }
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// False when the guard holds the pair now: then nothing more is applied.
    pub(super) fn delete_all(&mut self, confirmed: &BTreeSet<String>) -> Result<bool, Stop> {
        let nodes = self.leaving_nodes()?;
        let mut leaving = Leaving::default();
        for node in &nodes {
            self.collect(*node, &nodes, &mut leaving)?;
        }
        let (released, new): (Vec<String>, Vec<String>) = leaving
            .entries
            .keys()
            .cloned()
            .partition(|path| confirmed.contains(path));
        self.trash(&released, &mut leaving)?;
        if !new.is_empty() {
            let batch = DeleteBatch {
                local: &[],
                remote: &new,
            };
            match self.setup.guard.evaluate(self.pair.id, &batch) {
                Ok(Verdict::Release) => self.trash(&new, &mut leaving)?,
                // Paused since the run began.
                Ok(Verdict::Hold(_)) | Err(GuardError::Paused) => return Ok(false),
                Err(error) => return Err(error.into()),
            }
        }
        for node in nodes {
            let left = self.entries_of(node)?;
            let is_done = |e: &Entry| e.problem == Some(Problem::TrashUnavailable);
            if left.iter().all(is_done) {
                self.finish(node)?;
            } else {
                self.waiting.insert(node);
            }
        }
        Ok(true)
    }

    /// Takes the tombstones, and the live rows whose node is outside the pair now. A node that never was in the
    /// pair is finished here.
    fn leaving_nodes(&mut self) -> Result<HashSet<Uuid>, Stop> {
        let mut nodes = HashSet::new();
        for (node, _) in std::mem::take(&mut self.tombstones) {
            if node == self.pair.server_node_id {
                tracing::error!(
                    pair_id = self.pair.id,
                    "the server folder of this pair was deleted; nothing is deleted here"
                );
                self.finish(node)?;
            } else {
                nodes.insert(node);
            }
        }
        let (mut never_here, waits) = (Vec::new(), self.waits_for_a_folder());
        let open: Vec<(Uuid, Why)> = self.open.iter().map(|(node, o)| (*node, o.why)).collect();
        for (node, why) in open {
            let outside = match why {
                Why::Excluded => true,
                Why::NoParent => !waits.contains(&node),
                Why::New | Why::Taken(_) => false,
            };
            if !outside {
                continue;
            }
            self.open.remove(&node);
            if self.entries_of(node)?.is_empty() {
                never_here.push(node);
            } else {
                nodes.insert(node);
            }
        }
        self.setup
            .index
            .finish_rows(self.pair.id, &never_here, self.read_to)?;
        Ok(nodes)
    }

    /// Rows without a folder here whose folder, or one above it, has a row that still waits.
    fn waits_for_a_folder(&self) -> HashSet<Uuid> {
        let mut waits = HashSet::new();
        loop {
            let before = waits.len();
            for (node, open) in &self.open {
                let Some(parent) = open.row.item.parent_id else {
                    continue;
                };
                let parent_waits = self.waiting.contains(&parent)
                    || waits.contains(&parent)
                    || self.open.get(&parent).is_some_and(|p| {
                        matches!(p.why, Why::New | Why::Taken(_))
                    })
                    // Its folder is here, but inside itself until something else moved.
                    || (open.why == Why::NoParent && self.is_here(parent));
                if parent_waits {
                    waits.insert(*node);
                }
            }
            if waits.len() == before {
                return waits;
            }
        }
    }

    fn is_here(&self, node: Uuid) -> bool {
        self.entries_of(node)
            .is_ok_and(|entries| !entries.is_empty())
    }

    fn collect(
        &mut self,
        node: Uuid,
        nodes: &HashSet<Uuid>,
        leaving: &mut Leaving,
    ) -> Result<(), Stop> {
        let may_be_old = self.may_be_old(node);
        for entry in self.entries_of(node)? {
            let path = entry.rel_path.clone();
            if may_be_old || !self.is_clean(&entry) {
                leaving.stuck.insert(path);
                continue;
            }
            if entry.content_hash.is_none() {
                for below in self.setup.index.entries_under(self.pair.id, &path)? {
                    self.collect_below(below, nodes, leaving);
                }
            }
            leaving.entries.insert(path, entry);
        }
        Ok(())
    }

    fn collect_below(&self, entry: Entry, nodes: &HashSet<Uuid>, leaving: &mut Leaving) {
        // A new local file never waits for its folder, and neither does one the server refused for good: the folder
        // is made again for them.
        let Some(node) = entry.node_id else { return };
        if entry.state == EntryState::Dirty && entry.problem.is_some() {
            return;
        }
        let stays = !nodes.contains(&node)
            && (self.open.contains_key(&node)
                || self.waiting.contains(&node)
                || self.downloads.contains_key(&node));
        let path = entry.rel_path.clone();
        if stays || !self.is_clean(&entry) {
            leaving.stuck.insert(path);
        } else {
            leaving.entries.insert(path, entry);
        }
    }

    /// Files first, then folders from the inside out.
    fn trash(&self, paths: &[String], leaving: &mut Leaving) -> Result<(), Stop> {
        let entries: Vec<Entry> = paths
            .iter()
            .filter_map(|path| leaving.entries.get(path).cloned())
            .collect();
        let (files, folders): (Vec<_>, Vec<_>) =
            entries.iter().partition(|e| e.content_hash.is_some());
        for entry in files.into_iter().chain(folders.into_iter().rev()) {
            let path = &entry.rel_path;
            let is_folder = entry.content_hash.is_none();
            let _link = self.setup.link.lock();
            if (is_folder && leaving.is_stuck(path)) || !self.is_clean(entry) {
                leaving.stuck.insert(path.clone());
                continue;
            }
            // Something that is not synced is left in it. The folder stays with that, as a local one.
            if is_folder && !self.empty_out(path) {
                self.setup.index.remove_entry(self.pair.id, path)?;
                continue;
            }
            match self.setup.fs.trash(&self.root, path) {
                Ok(()) => self.setup.index.remove_entry(self.pair.id, path)?,
                Err(FsError::TrashUnavailable) => {
                    tracing::warn!(
                        pair_id = self.pair.id,
                        "no trash for a file that was deleted on the server; it stays"
                    );
                    let marked = Entry {
                        problem: Some(Problem::TrashUnavailable),
                        ..entry.clone()
                    };
                    self.setup.index.upsert_entries(&[marked])?;
                }
                Err(error) => {
                    self.refused("a delete", &error);
                    leaving.stuck.insert(path.clone());
                }
            }
        }
        Ok(())
    }

    /// True when nothing is left in `folder`. Finder writes its settings into any folder it shows, so those do not
    /// keep a deleted folder here (D46): when they are all that is left in it, they go to the trash before it.
    fn empty_out(&self, folder: &str) -> bool {
        let fs = &self.setup.fs;
        let Ok(listing) = fs.walk_folder(&self.root, folder) else {
            return false;
        };
        let settings: Vec<String> = listing
            .entries
            .iter()
            .filter(|e| e.stat.kind == EntryKind::File && e.name == FINDER_SETTINGS)
            .map(|e| format!("{folder}/{}", e.name))
            // A rule of the user may have made it a synced file like any other.
            .filter(|path| self.rules.excludes(path, false))
            .collect();
        if listing.unrepresentable > 0 || settings.len() != listing.entries.len() {
            return false;
        }
        settings
            .iter()
            .all(|path| match fs.trash(&self.root, path) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(pair_id = self.pair.id, %error, "a folder keeps its Finder settings");
                    false
                }
            })
    }
}
