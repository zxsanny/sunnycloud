//! What the index knows: matched by node, whatever its name is now.

use sync_core::SyncError;
use sync_core_proto::ListingItem;

use super::Merge;
use super::tree::Tree;
use crate::change_applier::{gone_row, matches};
use crate::local_index::{Entry, EntryState, KeptRow, MergeKind};
use crate::pair_worker::{PairServer, Seen, Stop};
use crate::platform_fs::PlatformFs;

/// What happens to an entry.
enum Fate {
    Stays,
    /// Nothing is left of it here.
    Removed,
    /// The file is new to the server.
    Forgotten,
    /// Deleted on the server.
    Deleted,
}

impl<F: PlatformFs, S: PairServer> Merge<'_, F, S> {
    /// Takes the node from what the server does not have any more. Returns a row for everything that was deleted
    /// there.
    pub(super) async fn known(&self, tree: &Tree) -> Result<Vec<KeptRow>, Stop> {
        let (index, mut forgotten, mut deleted) = (&self.setup.index, Vec::new(), Vec::new());
        for entry in index.entries(self.pair.id)? {
            let Some(node) = entry.node_id else { continue };
            let is_folder = entry.content_hash.is_none();
            if self.rules.excludes(&entry.rel_path, is_folder) {
                continue;
            }
            match self.fate(&entry, tree.get(node)).await? {
                Fate::Stays => {}
                Fate::Removed => index.remove_entry(self.pair.id, &entry.rel_path)?,
                Fate::Forgotten => forgotten.push(without_node(entry)),
                Fate::Deleted => deleted.push(gone_row(&entry, node, None, 0)),
            }
        }
        index.upsert_entries(&forgotten)?;
        Ok(deleted)
    }

    async fn fate(&self, entry: &Entry, listed: Option<&ListingItem>) -> Result<Fate, Stop> {
        let seen = self.look(&entry.rel_path);
        let keeps_all = self.kind == MergeKind::KeepAll;
        Ok(match (seen, listed) {
            (Seen::Gone, None) => Fate::Removed,
            // It comes back: whether the user deleted it, or a disk was replaced, is not known.
            (Seen::Gone, Some(_)) if keeps_all => Fate::Removed,
            // The pair worker sends the delete.
            (Seen::Gone, Some(_)) => Fate::Stays,
            (_, None) if keeps_all => Fate::Forgotten,
            (Seen::There(stat), None) if !is_synced(entry) || !matches(entry, &stat) => {
                Fate::Forgotten
            }
            (_, None) => Fate::Deleted,
            (Seen::There(stat), Some(item))
                if keeps_all
                    && is_synced(entry)
                    && matches(entry, &stat)
                    && self.is_from_a_lost_time(entry, item).await? =>
            {
                Fate::Forgotten
            }
            (_, Some(_)) => Fate::Stays,
        })
    }

    /// The server has another content of the file, and does not know the one that is here: it was restored from a
    /// backup older than that. Without this the content here would be replaced and be nowhere any more.
    async fn is_from_a_lost_time(&self, entry: &Entry, item: &ListingItem) -> Result<bool, Stop> {
        let Some(revision) = entry.revision_id else {
            return Ok(false);
        };
        if item.current_revision == Some(revision) || item.content_hash == entry.content_hash {
            return Ok(false);
        }
        match self.setup.server.get_revision(revision).await {
            Ok(_) => Ok(false),
            Err(SyncError::NotFound) => Ok(true),
            Err(error) => Err(error.into()),
        }
    }
}

fn is_synced(entry: &Entry) -> bool {
    entry.state == EntryState::Synced
}

/// The name on the server stays with it.
fn without_node(entry: Entry) -> Entry {
    Entry {
        node_id: None,
        revision_id: None,
        state: match entry.state {
            // Its content is in somebody's cloud: it is new when it is back.
            EntryState::SkippedPlaceholder => EntryState::SkippedPlaceholder,
            _ => EntryState::Dirty,
        },
        ..entry
    }
}
