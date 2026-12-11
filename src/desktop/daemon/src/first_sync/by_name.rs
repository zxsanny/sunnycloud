//! What the index does not know: matched by name, folder by folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use sc_names::{NameKey, escape_name, name_key, portable_check, validate_name};
use sync_core::{FileSource, HashCheckpoint, MemoryCheckpointStore, SyncError};
use sync_core_proto::{FileHash, ListingItem, NodeKind};
use uuid::Uuid;

use super::Merge;
use super::tree::Tree;
use crate::change_applier::{escaped_from, join, matches};
use crate::local_index::{Entry, EntryState};
use crate::pair_worker::{PairServer, Seen, Stop};
use crate::platform_fs::{EntryKind, FileStat, PlatformFs};

/// The files and folders of one local folder that no node stands for yet.
type Names = BTreeMap<String, FileStat>;

impl<F: PlatformFs, S: PairServer> Merge<'_, F, S> {
    /// Links what is the same here and there.
    pub(super) async fn by_name(&self, tree: &Tree) -> Result<(), Stop> {
        let mut unknown: HashMap<Uuid, Vec<&ListingItem>> = HashMap::new();
        for listed in tree.items() {
            if self.entries_of(listed.item.node_id)?.is_empty() {
                unknown.entry(listed.parent).or_default().push(&listed.item);
            }
        }
        // A folder is linked before what is in it is looked at.
        let nodes = tree.items().iter().map(|listed| listed.item.node_id);
        for folder in std::iter::once(self.pair.server_node_id).chain(nodes) {
            let Some(items) = unknown.remove(&folder) else {
                continue;
            };
            for path in self.folders_of(folder)? {
                let names = self.names(&path)?;
                for (item, name) in self.same_names(&items, names) {
                    self.link(item, &join(&path, &name)).await?;
                }
            }
        }
        Ok(())
    }

    fn names(&self, folder: &str) -> Result<Names, Stop> {
        let listing = match self.setup.fs.walk_folder(&self.root, folder) {
            Ok(listing) => listing,
            Err(error) => {
                tracing::debug!(pair_id = self.pair.id, %error, "a folder is not compared");
                return Ok(Names::new());
            }
        };
        let mut names = Names::new();
        for found in listing.entries {
            let path = join(folder, &found.name);
            let is_folder = found.stat.kind == EntryKind::Dir;
            let is_new = matches!(found.stat.kind, EntryKind::Dir | EntryKind::File)
                && !self.rules.excludes(&path, is_folder)
                && self.entry(&path)?.is_none_or(|e| e.node_id.is_none());
            if is_new {
                names.insert(found.name, found.stat);
            }
        }
        Ok(names)
    }

    /// Which of `names` each item has here. The exact name goes first: `a.txt` is `a.txt`, also when there is an
    /// `A.txt`.
    fn same_names<'i>(
        &self,
        items: &[&'i ListingItem],
        mut names: Names,
    ) -> Vec<(&'i ListingItem, String)> {
        let mut found = Vec::new();
        let mut left = items.to_vec();
        let mut find = |left: &mut Vec<&'i ListingItem>, name: &dyn Fn(&str) -> Option<String>| {
            left.retain(|item| {
                let here = name(&item.name).filter(|name| names.remove(name).is_some());
                let is_left = here.is_none();
                found.extend(here.map(|name| (*item, name)));
                is_left
            });
        };
        find(&mut left, &|name| Some(name.to_owned()));
        let profile = self.setup.fs.name_profile();
        find(&mut left, &|name| {
            let valid = validate_name(name).ok()?;
            if portable_check(&valid, profile).is_ok() {
                return None;
            }
            let escaped = escape_name(&valid, profile, &HashSet::new());
            Some(escaped.as_str().to_owned())
        });
        let key = |name: &str| Some(name_key(&validate_name(name).ok()?));
        let by_key: HashMap<NameKey, String> = names
            .keys()
            .rev()
            .filter_map(|name| Some((key(name)?, name.clone())))
            .collect();
        for item in left {
            if let Some(name) = key(&item.name).and_then(|key| by_key.get(&key)) {
                found.push((item, name.clone()));
            }
        }
        found
    }

    async fn link(&self, item: &ListingItem, path: &str) -> Result<(), Stop> {
        let Seen::There(stat) = self.look(path) else {
            return Ok(());
        };
        let hash = match (item.kind, stat.kind) {
            (NodeKind::Folder, EntryKind::Dir) => None,
            (NodeKind::File, EntryKind::File) => match self.hash(path).await? {
                Some(hash) if item.content_hash == Some(hash) => Some(hash),
                // The pair worker sends it as a new file.
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        let entry = Entry {
            pair_id: self.pair.id,
            rel_path: path.to_owned(),
            node_id: Some(item.node_id),
            revision_id: item.current_revision,
            content_hash: hash,
            size: stat.size,
            mtime_ns: stat.mtime_ns,
            file_id: stat.id,
            state: EntryState::Synced,
            settle_until: None,
            escaped_from: escaped_from(path, &item.name),
            staged_key: None,
            problem: None,
        };
        // Changed while it was hashed: its hint brings it back.
        if matches!(self.look(path), Seen::There(now) if matches(&entry, &now)) {
            self.setup.index.finish_upload(&entry)?;
        }
        Ok(())
    }

    /// `None` when the file cannot be read as it is now.
    async fn hash(&self, path: &str) -> Result<Option<FileHash>, Stop> {
        let source: Arc<dyn FileSource> = match self.setup.fs.open_for_read(&self.root, path) {
            Ok(source) => Arc::new(source),
            Err(error) => {
                tracing::debug!(pair_id = self.pair.id, %error, "a file is not compared");
                return Ok(None);
            }
        };
        // Nothing is uploaded here, so nothing is kept to go on with.
        let checkpoint = HashCheckpoint {
            store: Arc::new(MemoryCheckpointStore::new()),
            local_key: path.to_owned(),
            commit_id: Uuid::new_v4(),
        };
        match self.setup.server.hash_file(source, checkpoint).await {
            Ok(hashed) => Ok(Some(hashed.file_hash)),
            Err(SyncError::SourceChanged | SyncError::Io { .. }) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn entry(&self, path: &str) -> Result<Option<Entry>, Stop> {
        Ok(self.setup.index.get_entry(self.pair.id, path)?)
    }
}
