//! Folders, moves and names: everything a live row says except the content of a file.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use futures_util::future::{join as both, join_all};
use sync_core::SyncError;
use sync_core_proto::{ChangeItem, ListingItem, NodeKind};
use uuid::Uuid;

use super::downloads::Download;
use super::listing::{LISTINGS_AT_ONCE, gone_row, list_folder, live_row};
use super::names::{LocalName, Name, escaped_from, note_escaped};
use super::pass::{Open, Pass, Why, aside, join};
use crate::local_index::{Entry, EntryState, KeptRow};
use crate::pair_worker::{PairServer, Seen, Stop, split};
use crate::platform_fs::{EntryKind, PlatformFs};

pub(super) enum Placed {
    /// Nothing is left of the row.
    Done,
    /// Another row may have to go first.
    Later(Why),
    /// A local change or the disk stands in the way: not in this run.
    Waits,
    Download(Download),
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// Goes over the open rows, in the order of the feed, until nothing moves any more.
    pub(super) async fn place_all(&mut self) -> Result<(), Stop> {
        loop {
            let mut order: Vec<(u64, Uuid)> =
                self.open.values().map(|o| key(&o.row.item)).collect();
            order.sort_unstable();
            let is_folder = |node: &Uuid| {
                let row = self.open.get(node);
                row.is_some_and(|o| o.row.item.kind == NodeKind::Folder)
            };
            self.folders_ahead = order.iter().map(|o| o.1).filter(is_folder).collect();
            let mut moved = false;
            for (_, node) in order {
                // A listing may have replaced it since.
                let Some(Open { row, .. }) = self.open.remove(&node) else {
                    continue;
                };
                match self.place(&row).await? {
                    Placed::Later(why) => {
                        self.open.insert(node, Open { row, why });
                        continue;
                    }
                    Placed::Done => self.finish(node)?,
                    Placed::Waits => {
                        self.waiting.insert(node);
                    }
                    Placed::Download(_) => {
                        self.downloads.insert(node, row);
                    }
                }
                moved = true;
            }
            if !moved {
                self.listed.clear();
                return Ok(());
            }
        }
    }

    pub(super) async fn place(&mut self, row: &KeptRow) -> Result<Placed, Stop> {
        let item = &row.item;
        if item.node_id == self.pair.server_node_id {
            return Ok(Placed::Done);
        }
        let folders = self.folders_of(item)?;
        let entries = self.entries_of(item.node_id)?;
        let Some(first) = folders.first() else {
            return Ok(Placed::Later(Why::NoParent));
        };
        // On a case-sensitive disk `D` and `d` can be one folder of the server, so there may be two of each.
        let here = |e: &&Entry| folders.iter().any(|f| *f == split(&e.rel_path).0);
        let named = entries
            .iter()
            .find(|e| here(e) && e.server_name() == item.name);
        let entry = named.or_else(|| entries.iter().find(here));
        let folder = entry.map_or(first.as_str(), |e| split(&e.rel_path).0);
        let target = match named {
            Some(entry) => entry.rel_path.clone(),
            None => match self.local_name(folder, &item.name, &entries)? {
                LocalName::Is(name) => join(folder, &name),
                LocalName::Waits => return Ok(Placed::Waits),
                LocalName::Never => return Ok(Placed::Done),
            },
        };
        if named.is_none() && entry.is_some_and(|e| e.rel_path == target) {
            self.remember_name(&target, item)?;
        }
        let entry = entry.or_else(|| entries.first());
        let is_folder = item.kind == NodeKind::Folder;
        if self.rules.excludes(&target, is_folder) {
            return Ok(match entry {
                Some(_) => Placed::Later(Why::Excluded),
                None => Placed::Done,
            });
        }
        match entry {
            Some(entry) if is_folder => self.known_folder(row, entry, &entries, &target).await,
            Some(entry) => self.known_file(item, entry, target),
            None if is_folder => self.new_folder(row, &target).await,
            None => self.new_file(item, target),
        }
    }

    /// The local folders that are the parent of `item`; none when it is not in the pair.
    fn folders_of(&self, item: &ChangeItem) -> Result<Vec<String>, Stop> {
        let Some(parent) = item.parent_id else {
            return Ok(Vec::new());
        };
        if parent == self.pair.server_node_id {
            return Ok(vec![String::new()]);
        }
        let entries = self.entries_of(parent)?.into_iter();
        Ok(entries.map(|e| e.rel_path).collect())
    }

    async fn known_folder(
        &mut self,
        row: &KeptRow,
        entry: &Entry,
        all: &[Entry],
        target: &str,
    ) -> Result<Placed, Stop> {
        let node = row.item.node_id;
        let in_place = entry.rel_path == target;
        if in_place && !row.relist {
            return Ok(Placed::Done);
        }
        if self.may_be_old(node) {
            return Ok(Placed::Waits);
        }
        if !in_place {
            if let Some(not_moved) = self.move_to(entry, target, &row.item.name)? {
                return Ok(not_moved);
            }
            // The other spellings of this folder get its content one by one: what is listed below moves over.
            for other in all.iter().filter(|e| e.rel_path != entry.rel_path) {
                let index = &self.setup.index;
                index.remove_entry(self.pair.id, &other.rel_path)?;
            }
        }
        if !row.relist && all.len() == 1 {
            return Ok(Placed::Done);
        }
        let Some(mut rows) = self.list(row).await? else {
            return Ok(Placed::Waits);
        };
        if row.relist {
            rows.extend(self.no_longer_listed(target, row, &rows)?);
        }
        self.setup
            .index
            .keep_listing(self.pair.id, None, &rows, self.read_to)?;
        rows.into_iter().for_each(|row| self.add(row));
        Ok(Placed::Done)
    }

    fn known_file(
        &mut self,
        item: &ChangeItem,
        entry: &Entry,
        target: String,
    ) -> Result<Placed, Stop> {
        let Some((revision, hash)) = item.revision_id.zip(item.content_hash) else {
            return Ok(unusable(item));
        };
        let in_place = entry.rel_path == target;
        let same_revision = entry.revision_id == Some(revision);
        if in_place && same_revision {
            return Ok(Placed::Done);
        }
        if self.may_be_old(item.node_id) {
            return Ok(Placed::Waits);
        }
        if !in_place && let Some(not_moved) = self.move_to(entry, &target, &item.name)? {
            return Ok(not_moved);
        }
        if same_revision {
            return Ok(Placed::Done);
        }
        if entry.content_hash != Some(hash) {
            let now = self.entry(&target)?;
            if !now.is_some_and(|now| self.is_clean(&now)) {
                return Ok(Placed::Waits);
            }
            return Ok(Placed::Download(Download {
                node: item.node_id,
                escaped_from: escaped_from(&target, &item.name),
                path: target,
                revision,
                hash,
                replaces: true,
            }));
        }
        let setup = Arc::clone(&self.setup);
        let _link = setup.link.lock();
        let now = self.entry(&target)?.filter(|now| self.is_clean(now));
        Ok(match now {
            Some(now) => {
                let newer = Entry {
                    revision_id: Some(revision),
                    ..now
                };
                self.setup.index.upsert_entries(&[newer])?;
                Placed::Done
            }
            None => Placed::Waits,
        })
    }

    fn new_file(&mut self, item: &ChangeItem, target: String) -> Result<Placed, Stop> {
        let Some((revision, hash)) = item.revision_id.zip(item.content_hash) else {
            return Ok(unusable(item));
        };
        if self.may_be_old(item.node_id) || self.on_the_way.contains(&hash) {
            return Ok(Placed::Waits);
        }
        Ok(match self.name(&target, item.node_id)? {
            Name::Free => Placed::Download(Download {
                node: item.node_id,
                escaped_from: escaped_from(&target, &item.name),
                path: target,
                revision,
                hash,
                replaces: false,
            }),
            Name::Waits => Placed::Waits,
            Name::Taken(other) => Placed::Later(Why::Taken(other)),
        })
    }

    async fn new_folder(&mut self, row: &KeptRow, target: &str) -> Result<Placed, Stop> {
        let node = row.item.node_id;
        if self.may_be_old(node) {
            return Ok(Placed::Waits);
        }
        let is_local = |e: Option<Entry>| e.is_none_or(|e| e.node_id.is_none());
        let exists = match self.look(target) {
            Seen::There(stat) => stat.kind == EntryKind::Dir && is_local(self.entry(target)?),
            Seen::Gone | Seen::Unknown => false,
        };
        if !exists {
            match self.name(target, node)? {
                Name::Free => {}
                Name::Waits => return Ok(Placed::Waits),
                Name::Taken(other) => return Ok(Placed::Later(Why::Taken(other))),
            }
        }
        // It may have come from outside the pair: then the feed has no rows for what is in it.
        let Some(rows) = self.list(row).await? else {
            return Ok(Placed::Waits);
        };
        {
            let _link = self.setup.link.lock();
            let made = if exists {
                self.setup.fs.stat_no_follow(&self.root, target)
            } else {
                self.setup.fs.create_dir(&self.root, target)
            };
            let stat = match made {
                Ok(stat) if stat.kind == EntryKind::Dir => stat,
                Ok(_) => return Ok(Placed::Waits),
                Err(error) => {
                    self.refused("a new folder", &error);
                    return Ok(Placed::Waits);
                }
            };
            let entry = Entry {
                escaped_from: escaped_from(target, &row.item.name),
                ..self.new_entry(target, node, None, &stat)
            };
            note_escaped(&entry);
            let index = &self.setup.index;
            index.keep_listing(self.pair.id, Some(&entry), &rows, self.read_to)?;
        }
        rows.into_iter().for_each(|row| self.add(row));
        Ok(Placed::Done)
    }

    /// The live content of a folder as rows. It is read later than the feed, so it is newer than any kept row.
    /// `None` when the server does not have the folder any more.
    async fn list(&mut self, folder: &KeptRow) -> Result<Option<Vec<KeptRow>>, Stop> {
        let parent = folder.item.node_id;
        let items = match self.listed.remove(&parent) {
            Some(items) => items,
            None => match self.list_with_next(parent).await? {
                Ok(items) => items,
                Err(SyncError::NotFound) => return Ok(None),
                Err(error) => return Err(error.into()),
            },
        };
        let rows = items.into_iter().map(|item| KeptRow {
            relist: folder.relist && item.kind == NodeKind::Folder,
            item: live_row(item, parent, folder.item.seq),
        });
        Ok(Some(rows.collect()))
    }

    /// Lists `folder` and, at the same time, the folders that are made right after it.
    async fn list_with_next(
        &mut self,
        folder: Uuid,
    ) -> Result<Result<Vec<ListingItem>, SyncError>, Stop> {
        while self.folders_ahead.pop_front().is_some_and(|n| n != folder) {}
        let mut next = Vec::new();
        while next.len() + 1 < LISTINGS_AT_ONCE
            && let Some(node) = self.folders_ahead.front().copied()
        {
            // One without a place yet may not belong to the pair, and one that is here is not listed at all.
            let Some(Open { row, .. }) = self.open.get(&node) else {
                break;
            };
            if self.folders_of(&row.item)?.is_empty() || !self.entries_of(node)?.is_empty() {
                break;
            }
            self.folders_ahead.pop_front();
            next.push(node);
        }
        let server = self.setup.server.as_ref();
        let others = next.iter().map(|node| list_folder(server, *node));
        let (listed, others) = both(list_folder(server, folder), join_all(others)).await;
        for (node, items) in next.into_iter().zip(others) {
            // One that failed is asked for again when it is its turn.
            if let Ok(items) = items {
                self.listed.insert(node, items);
            }
        }
        Ok(listed)
    }

    /// What is right below the folder at `path` here and was deleted with it on the server: the feed says so only
    /// about the folder.
    fn no_longer_listed(
        &self,
        path: &str,
        folder: &KeptRow,
        listed: &[KeptRow],
    ) -> Result<Vec<KeptRow>, Stop> {
        let listed: HashSet<Uuid> = listed.iter().map(|row| row.item.node_id).collect();
        let sent = self.setup.link.lock();
        let mut gone = BTreeMap::new();
        for entry in self.setup.index.entries_under(self.pair.id, path)? {
            let Some(node) = entry.node_id else { continue };
            let has_row = self.open.contains_key(&node) || self.waiting.contains(&node);
            if split(&entry.rel_path).0 != path
                || listed.contains(&node)
                || sent.contains(&node)
                || has_row
                || self.downloads.contains_key(&node)
            {
                continue;
            }
            let row = gone_row(&entry, node, Some(folder.item.node_id), folder.item.seq);
            gone.insert(node, row);
        }
        Ok(gone.into_values().collect())
    }

    /// Nothing below the folder is being sent or was changed a moment ago: its hints and its upload name the old
    /// path. A file the server refused for good does not hold its folder back.
    pub(super) fn is_settled_below(&self, folder: &Entry) -> Result<bool, Stop> {
        if folder.content_hash.is_some() {
            return Ok(true);
        }
        let index = &self.setup.index;
        let below = index.entries_under(self.pair.id, &folder.rel_path)?;
        Ok(below
            .iter()
            .all(|e| (e.state == EntryState::Dirty && e.problem.is_some()) || self.is_clean(e)))
    }

    /// Two or more files that have each other's names: one of them waits under a temp name. False when there are
    /// none.
    pub(super) fn step_aside(&mut self) -> Result<bool, Stop> {
        let Some(node) = self.in_a_circle() else {
            return Ok(false);
        };
        let Some(entry) = self.entries_of(node)?.into_iter().next() else {
            return Ok(false);
        };
        let target = aside(split(&entry.rel_path).0, node);
        let temp_name = split(&target).1;
        Ok(self.move_to(&entry, &target, temp_name)?.is_none())
    }

    fn in_a_circle(&self) -> Option<Uuid> {
        let next = |node: &Uuid| match self.open.get(node)?.why {
            Why::Taken(other) => Some(other),
            _ => None,
        };
        self.open.keys().copied().find(|start| {
            let mut at = next(start);
            for _ in 0..self.open.len() {
                match at {
                    Some(node) if node == *start => return true,
                    Some(node) => at = next(&node),
                    None => return false,
                }
            }
            false
        })
    }
}

fn key(item: &ChangeItem) -> (u64, Uuid) {
    (item.seq, item.node_id)
}

fn unusable(item: &ChangeItem) -> Placed {
    tracing::error!(node = %item.node_id, "a feed row of a file has no revision; it is left out");
    Placed::Done
}
