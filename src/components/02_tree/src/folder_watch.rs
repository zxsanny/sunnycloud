//! Live updates of an open shared folder (D3, 2026-12-17): the picture that a member's page holds, and what changed
//! since. This file decides which items of the owner a member hears about: only those that are in the open folder
//! now, or that the page held before.

use contracts::{FolderChanges, FolderWatch, FolderWatchError, SharedScope, TreeReaderError};
use uuid::Uuid;

use crate::reader;
use crate::shared::PgSharedTree;
use crate::shared_repo::{self, WatchedFolder};

/// The most items one open folder may have: about 60 bytes each, for as long as the page is open.
pub(crate) const WATCH_LIMIT: usize = 50_000;

/// The most changes of the owner that one call reads, so a page that was away for long is served in parts.
pub(crate) const CHANGE_BATCH: usize = 500;

/// The preview states of this many items are asked for at once, as for a full page of a listing.
const STATE_BATCH: usize = 1_000;

impl PgSharedTree {
    /// Another limit than [`WATCH_LIMIT`], for tests.
    pub fn with_watch_limit(mut self, items: usize) -> Self {
        self.watch_limit = items;
        self
    }

    /// Another number than [`CHANGE_BATCH`], for tests.
    pub fn with_change_batch(mut self, changes: usize) -> Self {
        self.change_batch = changes;
        self
    }

    pub(crate) async fn start_watch(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
    ) -> Result<FolderWatch, FolderWatchError> {
        let folder = WatchedFolder::new(scope, folder_id);
        let watch = self
            .reader
            .read(scope.owner(), async |tx| {
                shared_repo::watched_items(tx, &folder, self.watch_limit)
                    .await
                    .map_err(reader::unexpected)?
                    .ok_or(TreeReaderError::NotFound)
            })
            .await?;
        self.within_limit(&watch)?;
        Ok(watch)
    }

    pub(crate) async fn changes_since(
        &self,
        scope: &SharedScope,
        watch: &mut FolderWatch,
    ) -> Result<FolderChanges, FolderWatchError> {
        let folder = WatchedFolder::new(scope, watch.folder_id);
        let seq = watch.seq;
        let changed = self
            .reader
            .read(scope.owner(), async |tx| {
                shared_repo::changed_since(tx, &folder, seq, self.change_batch)
                    .await
                    .map_err(reader::unexpected)?
                    .ok_or(TreeReaderError::NotFound)
            })
            .await?;
        let mut changes = FolderChanges {
            more: changed.nodes.len() >= self.change_batch,
            ..FolderChanges::default()
        };
        for node in changed.nodes {
            watch.seq = node.seq;
            if let Some(item) = node.here {
                watch.items.insert(item.id, item.content_hash);
                changes.here.push(item);
            } else if watch.items.remove(&node.id).is_some() || node.deleted_here {
                // Deleted here and not held: it came and went between two calls, and the page may have listed it.
                changes.gone.push((node.id, node.seq));
            }
        }
        for vault in changed.vaults {
            if watch.items.remove(&vault).is_some() {
                changes.gone.push((vault, watch.seq));
            }
        }
        self.within_limit(watch)?;
        for items in changes.here.chunks_mut(STATE_BATCH) {
            self.reader.fill_thumb_states(scope.owner(), items).await?;
        }
        Ok(changes)
    }

    fn within_limit(&self, watch: &FolderWatch) -> Result<(), FolderWatchError> {
        if watch.items.len() > self.watch_limit {
            return Err(FolderWatchError::TooLarge);
        }
        Ok(())
    }
}
