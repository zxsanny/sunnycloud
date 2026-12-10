use std::collections::BTreeMap;
use std::collections::BTreeSet;

use sync_core::SyncError;

use super::changes::{Pass, Seen, replaced};
use super::outcome::{Refusal, Stop, refusal};
use super::server::PairServer;
use crate::delete_guard::{DeleteBatch, GuardError, RootCheck, Verdict};
use crate::local_index::{Entry, EntryState};
use crate::platform_fs::PlatformFs;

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
        let gone = self.still_gone(paths)?;
        if gone.is_empty() {
            return Ok(());
        }
        if !confirmed {
            let local: Vec<String> = gone.keys().cloned().collect();
            let batch = DeleteBatch {
                local: &local,
                remote: &[],
            };
            match self.ctx.guard.evaluate(self.pair.id, &batch) {
                Ok(Verdict::Release) => {}
                Ok(Verdict::Hold(_)) => return self.hold(gone.into_values()),
                // Paused since the pass began: the rescan after it finds them again.
                Err(GuardError::Paused) => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
        let (files, folders): (Vec<Entry>, Vec<Entry>) =
            gone.into_values().partition(|e| e.content_hash.is_some());
        for file in &files {
            self.delete(file).await?;
        }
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
                    Ok(_) => continue,
                    Err(SyncError::NotFound) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            self.delete(folder).await?;
        }
        Ok(())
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
                if gone_now {
                    gone.insert(entry.rel_path.clone(), entry);
                }
            }
        }
        Ok(gone)
    }

    fn hold(&self, entries: impl Iterator<Item = Entry>) -> Result<(), Stop> {
        let held: Vec<Entry> = entries
            .map(|entry| Entry {
                state: EntryState::DeleteHeld,
                ..entry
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
                Ok(()) | Err(SyncError::NotFound | SyncError::EditedSince { .. }) => {}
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
