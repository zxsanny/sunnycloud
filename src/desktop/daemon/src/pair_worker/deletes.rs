use std::collections::{BTreeMap, BTreeSet, HashMap};

use sc_names::validate_name;
use sync_core::SyncError;

use super::changes::{Pass, Seen, replaced, split};
use super::outcome::{Refusal, Stop, refusal};
use super::server::PairServer;
use crate::delete_guard::{DeleteBatch, GuardError, RootCheck, Verdict};
use crate::local_index::{Entry, EntryState};
use crate::platform_fs::{EntryKind, FileStat, FsError, PlatformFs};

/// What has a name the server does not accept, by folder. `None`: the folder cannot be listed.
type RefusedNames = HashMap<String, Option<Vec<FileStat>>>;

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// Deletes on the server what is gone here. Without `confirmed` the guard decides first; with it the user
    /// already did. Either way a path that is back on disk is left alone.
    pub(super) async fn send_deletes(
        &self,
        paths: &BTreeSet<String>,
        confirmed: bool,
    ) -> Result<(), Stop> {
        if paths.is_empty() {
            return Ok(());
        }
        // An unmounted root looks like a folder whose files are all gone. Once it is back, a rescan follows.
        let root = self
            .ctx
            .guard
            .check_root(self.ctx.fs.as_ref(), self.pair.id)?;
        if root != RootCheck::Healthy {
            return Ok(());
        }
        let gone = {
            // One step for the change applier: the deletes a user takes back between the look and the guard's answer
            // would be held once more.
            let _link = self.ctx.link.lock();
            let gone = self.still_gone(paths)?;
            if gone.is_empty() || (!confirmed && !self.may_go(&gone)?) {
                return Ok(());
            }
            gone
        };
        let (files, folders): (Vec<Entry>, Vec<Entry>) =
            gone.into_values().partition(|e| e.content_hash.is_some());
        for file in &files {
            self.delete(file).await?;
        }
        let mut still_used = Vec::new();
        // What is in a folder sorts after it.
        for folder in folders.iter().rev() {
            if self.shares_node(folder)? {
                // The other folder still needs the node.
                self.ctx
                    .index
                    .remove_entry(self.pair.id, &folder.rel_path)?;
                continue;
            }
            if let Some(node) = folder.node_id {
                // Deleting a folder takes everything in it, so a file that another device changed or added
                // keeps its folder.
                match self.ctx.server.list_children(node, None).await {
                    Ok(page) if page.items.is_empty() => {}
                    Ok(_) => {
                        still_used.push(folder);
                        continue;
                    }
                    Err(SyncError::NotFound) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            self.delete(folder).await?;
        }
        for folder in still_used.into_iter().rev() {
            self.bring_back(folder)?;
        }
        Ok(())
    }

    /// The server's folder has something another device put there, so it is needed here as well. What is in it
    /// comes with the feed.
    fn bring_back(&self, folder: &Entry) -> Result<(), Stop> {
        let _link = self.ctx.link.lock();
        // The change applier may have moved or removed it meanwhile.
        let is_known = self
            .entry(&folder.rel_path)?
            .is_some_and(|now| now.node_id == folder.node_id);
        if !is_known || !matches!(self.look(&folder.rel_path), Seen::Gone) {
            return Ok(());
        }
        match self.ctx.fs.create_dir(&self.root, &folder.rel_path) {
            Ok(stat) => self.store(&Entry {
                file_id: stat.id,
                mtime_ns: stat.mtime_ns,
                state: EntryState::Synced,
                ..folder.clone()
            }),
            Err(error) => {
                tracing::warn!(pair_id = self.pair.id, %error, "a folder the server still has cannot be made again");
                Ok(())
            }
        }
    }

    /// The entries of `paths` and of everything below them that are not on disk.
    fn still_gone(&self, paths: &BTreeSet<String>) -> Result<BTreeMap<String, Entry>, Stop> {
        let mut gone = BTreeMap::new();
        for path in paths {
            let below = self.ctx.index.entries_under(self.pair.id, path)?;
            for entry in self.entry(path)?.into_iter().chain(below) {
                let gone_now = match self.look(&entry.rel_path) {
                    Seen::There(stat) => replaced(&entry, &stat),
                    Seen::Gone => true,
                    Seen::Unknown => false,
                };
                if gone_now && entry.state != EntryState::SkippedPlaceholder {
                    gone.insert(entry.rel_path.clone(), entry);
                }
            }
        }
        let mut refused = RefusedNames::new();
        let mut still_here = Vec::new();
        for path in gone.keys() {
            if self.has_refused_name_now(path, &mut refused)? {
                still_here.push(path.clone());
            }
        }
        for path in still_here {
            gone.remove(&path);
        }
        Ok(gone)
    }

    /// The user gave the file, or a folder it is in, a name the server does not accept. The server keeps its copy
    /// under the old name until there is one it accepts. The id tells, also after an edit.
    fn has_refused_name_now(&self, path: &str, listings: &mut RefusedNames) -> Result<bool, Stop> {
        let mut path = path;
        while !path.is_empty() {
            let folder = split(path).0;
            if let Some(entry) = self.entry(path)? {
                let refused = listings
                    .entry(folder.to_owned())
                    .or_insert_with(|| self.refused_names_in(folder));
                let is_folder = entry.content_hash.is_none();
                // A folder that cannot be listed says nothing about its files.
                if refused.as_ref().is_none_or(|refused| {
                    refused.iter().any(|stat| {
                        stat.id == entry.file_id && (stat.kind == EntryKind::Dir) == is_folder
                    })
                }) {
                    return Ok(true);
                }
            }
            path = folder;
        }
        Ok(false)
    }

    fn refused_names_in(&self, folder: &str) -> Option<Vec<FileStat>> {
        let fs = &self.ctx.fs;
        let listing = fs.walk_folder(&self.root, folder);
        match listing {
            Ok(listing) => {
                let entries = listing.entries.into_iter();
                let refused = entries.filter(|e| validate_name(&e.name).is_err());
                Some(refused.map(|e| e.stat).collect())
            }
            Err(error) if error.is_not_found() || matches!(error, FsError::EscapesRoot) => {
                Some(Vec::new())
            }
            Err(error) => {
                tracing::warn!(pair_id = self.pair.id, %error, "a folder cannot be listed; its deletes wait");
                None
            }
        }
    }

    /// False when the guard keeps them back.
    fn may_go(&self, gone: &BTreeMap<String, Entry>) -> Result<bool, Stop> {
        let local: Vec<String> = gone.keys().cloned().collect();
        let batch = DeleteBatch {
            local: &local,
            remote: &[],
        };
        match self.ctx.guard.evaluate(self.pair.id, &batch) {
            Ok(Verdict::Release) => Ok(true),
            Ok(Verdict::Hold(_)) => self.hold(gone.values()).map(|()| false),
            // Paused since the pass began: the rescan after it finds them again.
            Err(GuardError::Paused) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    fn hold<'a>(&self, entries: impl Iterator<Item = &'a Entry>) -> Result<(), Stop> {
        let held: Vec<Entry> = entries
            .map(|entry| Entry {
                state: EntryState::DeleteHeld,
                ..entry.clone()
            })
            .collect();
        Ok(self.ctx.index.upsert_entries(&held)?)
    }

    async fn delete(&self, entry: &Entry) -> Result<(), Stop> {
        let is_file = entry.content_hash.is_some();
        // A file whose revision is not known may hold another device's edit, so it is never deleted blindly.
        if let Some(node) = entry.node_id
            && (!is_file || entry.revision_id.is_some())
        {
            let base = entry.revision_id.filter(|_| is_file);
            match self.ctx.server.delete_node(node, base).await {
                // `EditedSince`: the edit wins. Without an entry here the feed brings the file back.
                Err(SyncError::EditedSince { .. }) => {}
                Ok(()) | Err(SyncError::NotFound) => {
                    self.ctx.link.lock().insert(node);
                }
                Err(error) => {
                    if let Refusal::Final(problem) = refusal(error)? {
                        return self.store(&Entry {
                            problem: Some(problem),
                            ..entry.clone()
                        });
                    }
                    return Ok(());
                }
            }
        }
        Ok(self.ctx.index.remove_entry(self.pair.id, &entry.rel_path)?)
    }
}
