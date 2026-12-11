//! The feed rows that are not applied yet (decision D23), and the two steps in which a download replaces a file.

use serde::{Deserialize, Serialize};
use sync_core_proto::{ChangeItem, ChangeState, Cursor, FileHash, NodeKind};
use uuid::Uuid;

use super::path_key::path_key;
use super::repo::{checkpoints, entries, kept_rows, meta, pairs};
use super::store::{CURSOR_KEY, is_case_insensitive};
use super::{Entry, EntryState, IndexError, KeptRow, LocalIndexStore};
use crate::platform_fs::FileId;

/// What a download that is being put in place replaces.
#[derive(Serialize, Deserialize)]
struct Undo {
    rel_path: String,
    /// `None`: there was no entry.
    old: Option<OldContent>,
}

#[derive(Serialize, Deserialize)]
struct OldContent {
    revision_id: Option<Uuid>,
    content_hash: Option<[u8; 32]>,
    size: u64,
    mtime_ns: i64,
    volume: u64,
    index: u64,
}

impl LocalIndexStore {
    /// Stores one page of the feed for every pair and moves the cursor past it, together. A newer row of a node
    /// replaces an older one.
    pub fn take_rows(&self, items: &[ChangeItem], cursor: Cursor) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            for pair_id in pairs::ids(&tx)? {
                for item in items {
                    let is_live_folder =
                        item.kind == NodeKind::Folder && item.state == ChangeState::Live;
                    let relist = is_live_folder
                        && kept_rows::get(&tx, pair_id, item.node_id)?
                            .is_some_and(|old| old.relist || old.item.state != ChangeState::Live);
                    let row = KeptRow {
                        item: item.clone(),
                        relist,
                    };
                    kept_rows::put(&tx, pair_id, &row)?;
                }
            }
            meta::set(&tx, CURSOR_KEY, &cursor.to_string())?;
            Ok(tx.commit()?)
        })
    }

    /// In the order of the feed.
    pub fn kept_rows(&self, pair_id: i64) -> Result<Vec<KeptRow>, IndexError> {
        let mut rows = self.read(|conn| Ok(kept_rows::of_pair(conn, pair_id)?))?;
        rows.sort_by_key(|row| row.item.seq);
        Ok(rows)
    }

    /// Stores what a listing of a folder found, together with the entry of the folder when it is new here. A row the
    /// feed brought after `read_to` may be newer than the listing and stays.
    pub fn keep_listing(
        &self,
        pair_id: i64,
        folder: Option<&Entry>,
        rows: &[KeptRow],
        read_to: u64,
    ) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            if let Some(folder) = folder {
                let key = path_key(&folder.rel_path, is_case_insensitive(&tx, pair_id)?)?;
                entries::upsert(&tx, folder, &key)?;
            }
            for row in rows {
                let known = kept_rows::get(&tx, pair_id, row.item.node_id)?;
                if known.is_none_or(|known| known.item.seq <= read_to) {
                    kept_rows::put(&tx, pair_id, row)?;
                }
            }
            Ok(tx.commit()?)
        })
    }

    /// The rows of these nodes are applied. One the feed brought after `read_to` is newer than what was applied and
    /// stays.
    pub fn finish_rows(
        &self,
        pair_id: i64,
        nodes: &[Uuid],
        read_to: u64,
    ) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            for node in nodes {
                let known = kept_rows::get(&tx, pair_id, *node)?;
                if known.is_some_and(|known| known.item.seq > read_to) {
                    kept_rows::set_undo(&tx, pair_id, *node, None)?;
                } else {
                    kept_rows::delete(&tx, pair_id, *node)?;
                }
            }
            Ok(tx.commit()?)
        })
    }

    /// Stores the entry of a download before its file gets the name, and keeps what it replaces with the kept row
    /// of the node until [`Self::finish_rows`], [`Self::keep_write`] or [`Self::undo_write`].
    pub fn begin_write(&self, new: &Entry, node: Uuid) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            let key = path_key(&new.rel_path, is_case_insensitive(&tx, new.pair_id)?)?;
            let old = entries::query(&tx, entries::BY_PATH, &[&new.pair_id, &key])?.pop();
            let undo = Undo {
                rel_path: new.rel_path.clone(),
                old: old.map(|old| OldContent {
                    revision_id: old.revision_id,
                    content_hash: old.content_hash.map(|hash| *hash.as_bytes()),
                    size: old.size,
                    mtime_ns: old.mtime_ns,
                    volume: old.file_id.volume,
                    index: old.file_id.index,
                }),
            };
            let undo = serde_json::to_string(&undo)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            kept_rows::set_undo(&tx, new.pair_id, node, Some(&undo))?;
            entries::upsert(&tx, new, &key)?;
            checkpoints::clear(&tx, new.pair_id, &key)?;
            Ok(tx.commit()?)
        })
    }

    /// The rename did not happen: the entry is what it was before [`Self::begin_write`]. The row stays.
    pub fn undo_write(&self, pair_id: i64, node: Uuid) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            let Some(undo) = kept_rows::undo(&tx, pair_id, node)? else {
                return Ok(());
            };
            let undo: Undo = serde_json::from_str(&undo).map_err(|_| IndexError::IndexCorrupt)?;
            let key = path_key(&undo.rel_path, is_case_insensitive(&tx, pair_id)?)?;
            let new = entries::query(&tx, entries::BY_PATH, &[&pair_id, &key])?.pop();
            match (undo.old, new) {
                (Some(old), Some(new)) => {
                    let entry = Entry {
                        revision_id: old.revision_id,
                        content_hash: old.content_hash.map(FileHash::from_bytes),
                        size: old.size,
                        mtime_ns: old.mtime_ns,
                        file_id: FileId {
                            volume: old.volume,
                            index: old.index,
                        },
                        state: EntryState::Synced,
                        ..new
                    };
                    entries::upsert(&tx, &entry, &key)?;
                }
                _ => entries::delete(&tx, pair_id, &key)?,
            }
            kept_rows::set_undo(&tx, pair_id, node, None)?;
            Ok(tx.commit()?)
        })
    }

    /// The rename did happen. The row stays: it may be a newer one by now.
    pub fn keep_write(&self, pair_id: i64, node: Uuid) -> Result<(), IndexError> {
        self.write(|conn| Ok(kept_rows::set_undo(conn, pair_id, node, None)?))
    }

    /// The nodes between [`Self::begin_write`] and the end of their rename: the daemon was stopped there.
    pub fn unfinished_writes(&self, pair_id: i64) -> Result<Vec<Uuid>, IndexError> {
        self.read(|conn| Ok(kept_rows::with_undo(conn, pair_id)?))
    }

    /// The user wants held deletes undone. The local ones lose their entries and get a row that brings them back,
    /// unless the feed has a newer one; the remote ones lose their entries and rows, so what is still on disk is
    /// new.
    pub fn restore_held(
        &self,
        pair_id: i64,
        local: &[Entry],
        bring_back: &[KeptRow],
        remote: &[Entry],
    ) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            let fold = is_case_insensitive(&tx, pair_id)?;
            for entry in local.iter().chain(remote) {
                let key = path_key(&entry.rel_path, fold)?;
                entries::delete(&tx, pair_id, &key)?;
                checkpoints::clear(&tx, pair_id, &key)?;
            }
            for row in bring_back {
                if kept_rows::get(&tx, pair_id, row.item.node_id)?.is_none() {
                    kept_rows::put(&tx, pair_id, row)?;
                }
            }
            for node in remote.iter().filter_map(|entry| entry.node_id) {
                kept_rows::delete(&tx, pair_id, node)?;
            }
            Ok(tx.commit()?)
        })
    }
}
