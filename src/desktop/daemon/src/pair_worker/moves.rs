//! Recognises what was renamed or moved, so that it becomes one `move_node` and nothing is sent again
//! (14 §5 step 4).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use sc_names::{NameKey, name_key, validate_name};
use sync_core::{FileSource, HashCheckpoint, MemoryCheckpointStore, SyncError};
use sync_core_proto::FileHash;
use uuid::Uuid;

use super::changes::{Pass, Seen, split};
use super::outcome::{Stop, refusal};
use super::server::PairServer;
use crate::local_changes::{Observed, Rules, scan};
use crate::local_index::Entry;
use crate::platform_fs::{FileStat, FsError, PlatformFs};

/// Size and time of a file.
type Stamp = (u64, i64);

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// The mapped folders among `paths` that are not on disk.
    pub(super) fn vanished_folders<'a>(
        &self,
        paths: impl Iterator<Item = &'a String>,
    ) -> Result<Vec<String>, Stop> {
        let mut vanished = Vec::new();
        for path in paths {
            if let Some(entry) = self.entry(path)?
                && entry.content_hash.is_none()
                && matches!(self.look(&entry.rel_path), Seen::Gone)
            {
                vanished.push(entry.rel_path);
            }
        }
        Ok(vanished)
    }

    /// Moves the known file that is at `path` now and no longer where it was, or that only got another
    /// spelling. Its content is compared afterwards like that of any other file. Linux gives the id of a deleted
    /// file to the next new one, so size and time have to match as well: a share link must not end at another
    /// file.
    pub(super) async fn follow_file(
        &self,
        known: Option<Entry>,
        path: &str,
        stat: &FileStat,
    ) -> Result<(), Stop> {
        let origin = match known {
            Some(known) => Some(known),
            None => self
                .ctx
                .index
                .find_by_file_id(self.pair.id, stat.id)?
                .into_iter()
                .find(|e| {
                    e.node_id.is_some()
                        && same_file(e, stat)
                        && matches!(self.look(&e.rel_path), Seen::Gone)
                }),
        };
        if let Some(origin) = origin
            && let Some(parent) = self.folder(split(path).0).await?
        {
            let moved = Entry {
                rel_path: path.to_owned(),
                problem: None,
                ..origin.clone()
            };
            self.relocate(&origin, parent, &moved).await?;
        }
        Ok(())
    }

    /// The known folder that is at `path` now. Its id tells, but Linux gives the id of a deleted folder to the
    /// next new one, so something known has to be in it. Where ids are not kept (some network and FAT file
    /// systems), a folder that is gone is it when both hold exactly the same files.
    pub(super) async fn folder_origin(
        &self,
        path: &str,
        stat: &FileStat,
    ) -> Result<Option<Entry>, Stop> {
        for entry in self.ctx.index.find_by_file_id(self.pair.id, stat.id)? {
            if self.can_move(&entry)? && self.is_folder_at(&entry, path, stat)? {
                return Ok(Some(entry));
            }
        }
        if self.vanished.is_empty() {
            return Ok(None);
        }
        let Some(here) = self.files_at(path) else {
            return Ok(None);
        };
        let mut stamps: Vec<Stamp> = here.iter().map(|(_, stamp)| *stamp).collect();
        stamps.sort_unstable();
        let mut content = None;
        for path in &self.vanished {
            // One that was moved in this pass has no entry any more.
            let Some(entry) = self.entry(path)? else {
                continue;
            };
            let mut then = self.files_of(&entry)?;
            if then.is_empty() || !then.iter().map(|(stamp, _)| stamp).eq(&stamps) {
                continue;
            }
            if content.is_none() {
                // Files that kept their ids were moved one by one into a folder that really is new. It must not
                // get the node of the old one, and its share links with it.
                if self.any_kept_its_id(&here)? {
                    return Ok(None);
                }
                content = Some(self.hash_all(&here).await?);
            }
            then.sort_unstable_by_key(key_of);
            if content.as_ref() == Some(&Some(then)) && self.can_move(&entry)? {
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }

    /// Moves the node of `origin` to where `moved` is and takes the index along, with everything below it.
    /// False when the server refuses: then the path is sent as a new one, and the old one becomes a delete.
    pub(super) async fn relocate(
        &self,
        origin: &Entry,
        parent: Uuid,
        moved: &Entry,
    ) -> Result<bool, Stop> {
        // An escaped name is only of this disk. A name the user gave is the new name everywhere.
        let has_its_name = split(&origin.rel_path).1 == split(&moved.rel_path).1;
        let moved = &Entry {
            escaped_from: origin.escaped_from.clone().filter(|_| has_its_name),
            ..moved.clone()
        };
        if let Some(node) = origin.node_id {
            let name = moved.server_name();
            if let Err(error) = self.ctx.server.move_node(node, parent, name).await {
                refusal(error)?;
                return Ok(false);
            }
        }
        let mut sent = self.ctx.link.lock();
        sent.extend(origin.node_id);
        self.ctx.index.move_entry(&origin.rel_path, moved)?;
        Ok(true)
    }

    /// On a case-sensitive disk `D` and `d` are two folders, and both are the one folder the server can have.
    pub(super) fn shares_node(&self, entry: &Entry) -> Result<bool, Stop> {
        Ok(match entry.node_id {
            Some(node) => self.ctx.index.find_by_node(self.pair.id, node)?.len() > 1,
            None => false,
        })
    }

    /// `paths` as they are spelled on disk. On a case-insensitive root every spelling finds the file, so a hint
    /// with the old one looks as good as the new one. A path whose folder cannot be listed is left out: it
    /// keeps its state.
    pub(super) fn spelled(&self, paths: &BTreeSet<String>) -> BTreeSet<String> {
        let mut listings = HashMap::new();
        paths
            .iter()
            .filter_map(|path| self.spelling(path, &mut listings))
            .collect()
    }

    fn spelling(
        &self,
        path: &str,
        listings: &mut HashMap<String, Option<HashMap<NameKey, String>>>,
    ) -> Option<String> {
        let mut found = String::new();
        for name in path.split('/') {
            let listing = listings
                .entry(found.clone())
                .or_insert_with(|| self.names_in(&found));
            let key = name_key(&validate_name(name).ok()?);
            let Some(name) = listing.as_ref()?.get(&key) else {
                // Nothing is there under any spelling.
                return Some(path.to_owned());
            };
            if !found.is_empty() {
                found.push('/');
            }
            found.push_str(name);
        }
        Some(found)
    }

    /// `None` when the folder cannot be listed.
    fn names_in(&self, folder: &str) -> Option<HashMap<NameKey, String>> {
        let fs = &self.ctx.fs;
        let listing = fs.walk_folder(&self.root, folder);
        match listing {
            Ok(listing) => Some(
                listing
                    .entries
                    .into_iter()
                    .filter_map(|e| Some((name_key(&validate_name(&e.name).ok()?), e.name)))
                    .collect(),
            ),
            Err(error) => {
                tracing::debug!(pair_id = self.pair.id, %error, "a folder cannot be listed; what is in it keeps its state");
                None
            }
        }
    }

    /// The node is free to move: its folder is gone from where it was, and no other local folder uses it.
    fn can_move(&self, entry: &Entry) -> Result<bool, Stop> {
        Ok(entry.content_hash.is_none()
            && entry.node_id.is_some()
            && matches!(self.look(&entry.rel_path), Seen::Gone)
            && !self.shares_node(entry)?)
    }

    /// Something that was in the folder of `entry` is in the one at `path`. An empty folder still has the time
    /// it had.
    fn is_folder_at(&self, entry: &Entry, path: &str, stat: &FileStat) -> Result<bool, Stop> {
        let below = self
            .ctx
            .index
            .entries_under(self.pair.id, &entry.rel_path)?;
        let mut files = below.iter().filter(|e| e.content_hash.is_some()).peekable();
        if files.peek().is_none() {
            return Ok(entry.mtime_ns == stat.mtime_ns);
        }
        Ok(files.any(|file| {
            let Some(rest) = file.rel_path.strip_prefix(&entry.rel_path) else {
                return false;
            };
            match self.look(&format!("{path}{rest}")) {
                Seen::There(now) => file.file_id == now.id && same_file(file, &now),
                Seen::Gone | Seen::Unknown => false,
            }
        }))
    }

    fn any_kept_its_id(&self, files: &[(String, Stamp)]) -> Result<bool, Stop> {
        for (path, _) in files {
            if let Seen::There(stat) = self.look(path) {
                let known = self.ctx.index.find_by_file_id(self.pair.id, stat.id)?;
                if known.iter().any(|e| same_file(e, &stat)) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The synced files below the folder of `entry`, by size and time.
    fn files_of(&self, entry: &Entry) -> Result<Vec<(Stamp, FileHash)>, Stop> {
        let below = self
            .ctx
            .index
            .entries_under(self.pair.id, &entry.rel_path)?;
        let mut files: Vec<_> = below
            .into_iter()
            .filter_map(|e| Some(((e.size, e.mtime_ns), e.content_hash?)))
            .collect();
        files.sort_unstable_by_key(|(stamp, _)| *stamp);
        Ok(files)
    }

    /// The files below the folder `path` that are synced at all. `None` when they cannot be listed.
    fn files_at(&self, path: &str) -> Option<Vec<(String, Stamp)>> {
        let rules = Rules::parse(&self.pair.rules, self.pair.case_insensitive)
            .inspect_err(|error| tracing::error!(pair_id = self.pair.id, %error, "stored rules"))
            .ok()?;
        let found = scan(self.ctx.fs.as_ref(), &self.root, &rules, path, Vec::new());
        let found = found
            .inspect_err(|error| tracing::debug!(%error, "a new folder cannot be listed"))
            .ok()?;
        let files = found.changed.into_iter().filter_map(|(path, seen)| {
            let Observed::File { size, mtime_ns } = seen else {
                return None;
            };
            Some((path, (size, mtime_ns)))
        });
        Some(files.collect())
    }

    /// `None` when one of the files cannot be read as it is now.
    async fn hash_all(
        &self,
        files: &[(String, Stamp)],
    ) -> Result<Option<Vec<(Stamp, FileHash)>>, Stop> {
        let mut hashes = Vec::with_capacity(files.len());
        for (path, stamp) in files {
            let source: Arc<dyn FileSource> = match self.ctx.fs.open_for_read(&self.root, path) {
                Ok(source) => Arc::new(source),
                Err(FsError::Io(_) | FsError::Locked | FsError::Placeholder) => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            // Nothing is uploaded here, so nothing is kept to go on with.
            let checkpoint = HashCheckpoint {
                store: Arc::new(MemoryCheckpointStore::new()),
                local_key: path.clone(),
                commit_id: self.new_id(),
            };
            match self.ctx.server.hash_file(source, checkpoint).await {
                Ok(hashed) => hashes.push((*stamp, hashed.file_hash)),
                Err(SyncError::SourceChanged | SyncError::Io { .. }) => return Ok(None),
                Err(error) => return Err(error.into()),
            }
        }
        hashes.sort_unstable_by_key(key_of);
        Ok(Some(hashes))
    }
}

fn same_file(entry: &Entry, stat: &FileStat) -> bool {
    entry.content_hash.is_some() && (entry.size, entry.mtime_ns) == (stat.size, stat.mtime_ns)
}

fn key_of((stamp, hash): &(Stamp, FileHash)) -> (Stamp, [u8; 32]) {
    (*stamp, *hash.as_bytes())
}
