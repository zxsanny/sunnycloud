use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::Connection;
use sync_core_proto::Cursor;
use tokio::sync::watch;
use uuid::Uuid;

use super::path_key::path_key;
use super::repo::{checkpoints, entries, meta, migrate, pairs};
use super::{Entry, EntryState, IndexError, NewPair, Pair, PairState};
use crate::platform_fs::FileId;

pub const INDEX_FILE_NAME: &str = "local-index.sqlite3";

pub(super) const CURSOR_KEY: &str = "cursor";
const ACCOUNT_KEY: &str = "account.root";

/// One writer connection (writes are serialised by its lock) and one read-only connection, so lookups never
/// wait for a write transaction. Every method is synchronous; async callers use a blocking task.
pub struct LocalIndexStore {
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
    changes: watch::Sender<()>,
}

impl LocalIndexStore {
    /// Opens `data_dir/local-index.sqlite3`, creating the directory and the file when missing and applying
    /// pending migrations. A damaged or newer index is reported without being modified.
    pub fn open(data_dir: &Path) -> Result<Self, IndexError> {
        fs::create_dir_all(data_dir)?;
        let file = data_dir.join(INDEX_FILE_NAME);
        let writer = migrate::open_writer(&file)?;
        let reader = migrate::open_reader(&file)?;
        Ok(Self {
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
            changes: watch::Sender::default(),
        })
    }

    /// Replaces the index with an empty one; the old file stays next to it as `.damaged`. Any open store on
    /// `data_dir` must be dropped first.
    pub fn rebuild(data_dir: &Path) -> Result<Self, IndexError> {
        let file = data_dir.join(INDEX_FILE_NAME);
        match fs::rename(&file, sidecar(&file, ".damaged")) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        for path in [
            sidecar(&file, "-wal"),
            sidecar(&file, "-shm"),
            sidecar(&file, "-journal"),
        ] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Self::open(data_dir)
    }

    pub fn add_pair(&self, pair: &NewPair) -> Result<i64, IndexError> {
        self.write(|conn| Ok(pairs::insert(conn, pair)?))
    }

    pub fn get_pair(&self, id: i64) -> Result<Option<Pair>, IndexError> {
        self.read(|conn| Ok(pairs::get(conn, id)?))
    }

    /// All pairs, the oldest first.
    pub fn pairs(&self) -> Result<Vec<Pair>, IndexError> {
        self.read(|conn| {
            let mut all = Vec::new();
            for id in pairs::ids(conn)? {
                all.extend(pairs::get(conn, id)?);
            }
            Ok(all)
        })
    }

    /// The pair owes a merge now: the feed says nothing again about files the old rules excluded. Returns whether
    /// the pair exists.
    pub fn set_rules(&self, id: i64, rules: &str) -> Result<bool, IndexError> {
        self.write(|conn| Ok(pairs::set_rules(conn, id, rules)?))
    }

    /// Forgets the pair and everything known about its files. Returns whether it existed.
    pub fn remove_pair(&self, id: i64) -> Result<bool, IndexError> {
        self.write(|conn| Ok(pairs::remove(conn, id)?))
    }

    /// Returns whether the pair exists.
    pub fn set_pair_state(
        &self,
        id: i64,
        state: PairState,
        hold_detail: Option<&str>,
    ) -> Result<bool, IndexError> {
        self.write(|conn| Ok(pairs::set_state(conn, id, state, hold_detail)?))
    }

    pub fn get_entry(&self, pair_id: i64, rel_path: &str) -> Result<Option<Entry>, IndexError> {
        self.read(|conn| {
            let Some(key) = lookup_key(conn, pair_id, rel_path)? else {
                return Ok(None);
            };
            Ok(entries::query(conn, entries::BY_PATH, &[&pair_id, &key])?
                .into_iter()
                .next())
        })
    }

    /// Inserts or updates every entry in one transaction. On a case-insensitive pair an entry whose path
    /// differs only in case from an existing one updates that entry, including its stored spelling.
    pub fn upsert_entries(&self, batch: &[Entry]) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            let mut case_insensitive: HashMap<i64, bool> = HashMap::new();
            for entry in batch {
                let fold = match case_insensitive.get(&entry.pair_id) {
                    Some(fold) => *fold,
                    None => {
                        let fold = is_case_insensitive(&tx, entry.pair_id)?;
                        case_insensitive.insert(entry.pair_id, fold);
                        fold
                    }
                };
                entries::upsert(&tx, entry, &path_key(&entry.rel_path, fold)?)?;
            }
            Ok(tx.commit()?)
        })
    }

    /// Stores the result of an upload and ends its resume state, together: a stop in between would send the
    /// file again under a new key, and a new file would get a conflict copy of itself.
    pub fn finish_upload(&self, entry: &Entry) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            let fold = is_case_insensitive(&tx, entry.pair_id)?;
            let key = path_key(&entry.rel_path, fold)?;
            entries::upsert(&tx, entry, &key)?;
            checkpoints::clear(&tx, entry.pair_id, &key)?;
            Ok(tx.commit()?)
        })
    }

    /// Forgets the entry and what was stored to resume its upload.
    pub fn remove_entry(&self, pair_id: i64, rel_path: &str) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            let key = path_key(rel_path, is_case_insensitive(&tx, pair_id)?)?;
            entries::delete(&tx, pair_id, &key)?;
            checkpoints::clear(&tx, pair_id, &key)?;
            Ok(tx.commit()?)
        })
    }

    /// Stores `to` in the place of the entry at `from`, in one transaction with everything below it. An upload
    /// that was under way below it goes on, because the server's folder is the same. The upload of the moved
    /// file itself starts again.
    pub fn move_entry(&self, from: &str, to: &Entry) -> Result<(), IndexError> {
        let pair_id = to.pair_id;
        self.write(|conn| {
            let tx = conn.transaction()?;
            let fold = is_case_insensitive(&tx, pair_id)?;
            let (from_key, to_key) = (path_key(from, fold)?, path_key(&to.rel_path, fold)?);
            let below = entries::under(&tx, pair_id, &from_key)?;
            entries::delete(&tx, pair_id, &from_key)?;
            entries::delete_under(&tx, pair_id, &from_key)?;
            checkpoints::clear(&tx, pair_id, &from_key)?;
            checkpoints::move_under(&tx, pair_id, &from_key, &to_key)?;
            entries::upsert(&tx, to, &to_key)?;
            let depth = from.split('/').count();
            for entry in below {
                let Some(rest) = entry.rel_path.splitn(depth + 1, '/').nth(depth) else {
                    continue;
                };
                let rel_path = format!("{}/{rest}", to.rel_path);
                let state = match entry.state {
                    // The hold names the old path. If the file is gone, the next rescan holds it again.
                    EntryState::DeleteHeld => EntryState::Dirty,
                    state => state,
                };
                let moved = Entry {
                    rel_path,
                    state,
                    ..entry
                };
                entries::upsert(&tx, &moved, &path_key(&moved.rel_path, fold)?)?;
            }
            Ok(tx.commit()?)
        })
    }

    pub fn entries_in_state(
        &self,
        pair_id: i64,
        state: EntryState,
    ) -> Result<Vec<Entry>, IndexError> {
        let sql = if state == EntryState::Synced {
            entries::SYNCED
        } else {
            entries::NOT_SYNCED
        };
        self.read(|conn| Ok(entries::query(conn, sql, &[&pair_id, &state.as_str()])?))
    }

    pub fn entries(&self, pair_id: i64) -> Result<Vec<Entry>, IndexError> {
        self.read(|conn| Ok(entries::query(conn, entries::OF_PAIR, &[&pair_id])?))
    }

    /// The entries strictly below the directory `rel_path`, at any depth. The directory's own entry is not included.
    pub fn entries_under(&self, pair_id: i64, rel_path: &str) -> Result<Vec<Entry>, IndexError> {
        self.read(|conn| {
            let Some(key) = lookup_key(conn, pair_id, rel_path)? else {
                return Ok(Vec::new());
            };
            Ok(entries::under(conn, pair_id, &key)?)
        })
    }

    /// The files and folders whose name on the server this disk cannot hold.
    pub fn escaped_entries(&self, pair_id: i64) -> Result<Vec<Entry>, IndexError> {
        self.read(|conn| Ok(entries::query(conn, entries::ESCAPED, &[&pair_id])?))
    }

    /// The files and folders that cannot be synced.
    pub fn entries_with_problem(&self, pair_id: i64) -> Result<Vec<Entry>, IndexError> {
        self.read(|conn| Ok(entries::query(conn, entries::WITH_PROBLEM, &[&pair_id])?))
    }

    /// How many entries of the pair have a problem, and how many an escaped name.
    pub fn counts(&self, pair_id: i64) -> Result<(u64, u64), IndexError> {
        self.read(|conn| Ok(entries::counts(conn, pair_id)?))
    }

    pub fn has_entries(&self, pair_id: i64) -> Result<bool, IndexError> {
        self.read(|conn| Ok(entries::any(conn, pair_id)?))
    }

    pub fn find_by_file_id(&self, pair_id: i64, file_id: FileId) -> Result<Vec<Entry>, IndexError> {
        let file_id = entries::file_id_text(file_id);
        self.read(|conn| {
            Ok(entries::query(
                conn,
                entries::BY_FILE_ID,
                &[&pair_id, &file_id],
            )?)
        })
    }

    pub fn find_by_node(&self, pair_id: i64, node_id: Uuid) -> Result<Vec<Entry>, IndexError> {
        self.read(|conn| {
            Ok(entries::query(
                conn,
                entries::BY_NODE,
                &[&pair_id, &node_id.as_bytes().as_slice()],
            )?)
        })
    }

    /// To be called with the root node of the signed-in account before the feed is read. When it is another account
    /// than before, the cursor goes: every pair is compared with the server again, and nothing is deleted.
    pub fn note_account(&self, root: Uuid) -> Result<(), IndexError> {
        let root = root.to_string();
        self.write(|conn| {
            let tx = conn.transaction()?;
            let known = meta::get(&tx, ACCOUNT_KEY)?;
            if known.as_ref() != Some(&root) {
                meta::set(&tx, ACCOUNT_KEY, &root)?;
                if known.is_some() {
                    meta::remove(&tx, CURSOR_KEY)?;
                }
            }
            Ok(tx.commit()?)
        })
    }

    pub fn account(&self) -> Result<Option<String>, IndexError> {
        self.meta_get(ACCOUNT_KEY)
    }

    /// The single feed cursor of the account: one `meta` row, written atomically.
    pub fn set_cursor(&self, cursor: Cursor) -> Result<(), IndexError> {
        self.meta_set(CURSOR_KEY, &cursor.to_string())
    }

    pub fn cursor(&self) -> Result<Option<Cursor>, IndexError> {
        self.meta_get(CURSOR_KEY)?
            .map(|text| text.parse().map_err(|_| IndexError::IndexCorrupt))
            .transpose()
    }

    pub fn meta_get(&self, key: &str) -> Result<Option<String>, IndexError> {
        self.read(|conn| Ok(meta::get(conn, key)?))
    }

    /// Tells that something was written, not what.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<(), IndexError> {
        self.write(|conn| Ok(meta::set(conn, key, value)?))
    }

    pub(super) fn read<T>(
        &self,
        op: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        op(&mut lock(&self.reader))
    }

    pub(super) fn write<T>(
        &self,
        op: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let done = op(&mut lock(&self.writer))?;
        self.changes.send_replace(());
        Ok(done)
    }
}

pub(super) fn is_case_insensitive(conn: &Connection, pair_id: i64) -> Result<bool, IndexError> {
    Ok(pairs::case_insensitive(conn, pair_id)?.unwrap_or(false))
}

/// `None` for a path the index cannot hold (a name over 255 bytes, a control character), so it has no entry.
fn lookup_key(
    conn: &Connection,
    pair_id: i64,
    rel_path: &str,
) -> Result<Option<String>, IndexError> {
    match path_key(rel_path, is_case_insensitive(conn, pair_id)?) {
        Ok(key) => Ok(Some(key)),
        Err(IndexError::InvalidPath(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Every operation is one statement or one transaction, so a panic elsewhere cannot leave a half-written state.
fn lock(connection: &Mutex<Connection>) -> MutexGuard<'_, Connection> {
    connection.lock().unwrap_or_else(PoisonError::into_inner)
}

fn sidecar(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}
