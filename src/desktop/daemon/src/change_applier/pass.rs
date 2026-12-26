use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::Arc;

use sync_core_proto::{ChangeState, FileHash, ListingItem};
use uuid::Uuid;

use super::start::settle_writes;
use super::{Applied, ApplierSetup};
use crate::delete_guard::RootCheck;
use crate::local_changes::Rules;
use crate::local_index::{Entry, EntryState, KeptRow, Pair, PairState};
use crate::pair_worker::{PairServer, Seen, Stop, look};
use crate::platform_fs::{EntryKind, FileStat, FsError, PlatformFs, TEMP_PREFIX};

/// Why a row is not placed yet, although nothing local stands in its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    New,
    /// Its folder is not in the pair, or not yet.
    NoParent,
    /// The rules exclude where it belongs.
    Excluded,
    /// The file of this node has its name and has a row itself.
    Taken(Uuid),
}

pub(super) struct Open {
    pub row: KeptRow,
    pub why: Why,
}

/// One run over the kept rows of a pair.
pub(super) struct Pass<F: PlatformFs, S> {
    pub setup: Arc<ApplierSetup<F, S>>,
    pub pair: Pair,
    pub root: Arc<F::Dir>,
    pub rules: Rules,
    /// Live rows that may still be placed in this run.
    pub open: BTreeMap<Uuid, Open>,
    pub tombstones: BTreeMap<Uuid, KeptRow>,
    /// Rows this run leaves alone.
    pub waiting: HashSet<Uuid>,
    /// Rows that only need content.
    pub downloads: BTreeMap<Uuid, KeptRow>,
    /// Content of new local files that may be on their way: the server has it, but its answer is not stored yet.
    /// Read after the rows, so a row of such a file never meets a set without it.
    pub on_the_way: HashSet<FileHash>,
    pub poll_again: bool,
    /// The folder rows still to come in this round over the open rows.
    pub folders_ahead: VecDeque<Uuid>,
    /// What the server has in folders that are made next, asked for together with an earlier one.
    pub listed: BTreeMap<Uuid, Vec<ListingItem>>,
    /// The last row of the feed this run knows. Newer ones may arrive while it is going.
    pub read_to: u64,
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// `None` while nothing is applied: the pair is paused, held, without its root or not merged yet.
    pub(super) fn open(setup: Arc<ApplierSetup<F, S>>) -> Result<Option<Self>, Stop> {
        let pair_id = setup.pair_id;
        if setup.guard.check_root(setup.fs.as_ref(), pair_id)? != RootCheck::Healthy {
            return Ok(None);
        }
        let pair = setup.index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
        if pair.state != PairState::Active || pair.merge_owed.is_some() {
            return Ok(None);
        }
        let rules = match Rules::parse(&pair.rules, pair.case_insensitive) {
            Ok(rules) => rules,
            Err(error) => {
                tracing::error!(pair_id, %error, "stored rules; no server change is applied");
                return Ok(None);
            }
        };
        let root = Arc::new(setup.fs.open_root(pair.local_root.as_ref())?);
        {
            // An earlier run that failed between an entry and its file.
            let _link = setup.link.lock();
            settle_writes(&setup, &root)?;
        }
        let mut pass = Self {
            setup,
            pair,
            root,
            rules,
            open: BTreeMap::new(),
            tombstones: BTreeMap::new(),
            waiting: HashSet::new(),
            downloads: BTreeMap::new(),
            on_the_way: HashSet::new(),
            poll_again: false,
            folders_ahead: VecDeque::new(),
            listed: BTreeMap::new(),
            read_to: 0,
        };
        for row in pass.setup.index.kept_rows(pair_id)? {
            pass.read_to = pass.read_to.max(row.item.seq);
            pass.add(row);
        }
        let dirty = pass
            .setup
            .index
            .entries_in_state(pair_id, EntryState::Dirty)?;
        pass.on_the_way = dirty
            .into_iter()
            .filter(|e| e.node_id.is_none() && e.problem.is_none())
            .filter_map(|e| e.content_hash)
            .collect();
        Ok(Some(pass))
    }

    pub(super) async fn run(mut self, confirmed: &BTreeSet<String>) -> Result<Applied, Stop> {
        // What moved out of a deleted folder goes first, so it is not deleted with it.
        self.place_all().await?;
        if self.delete_all(confirmed)? {
            self.place_all().await?;
            while self.step_aside()? {
                self.place_all().await?;
            }
            self.download_all().await?;
        }
        Ok(Applied {
            waiting: self.setup.index.kept_rows(self.pair.id)?.len(),
            poll_again: self.poll_again,
        })
    }

    /// A row of this run, or a newer one of the same node.
    pub(super) fn add(&mut self, row: KeptRow) {
        let node = row.item.node_id;
        self.waiting.remove(&node);
        self.downloads.remove(&node);
        self.open.remove(&node);
        self.tombstones.remove(&node);
        match row.item.state {
            ChangeState::Tombstone => {
                self.tombstones.insert(node, row);
            }
            ChangeState::Live => {
                let why = Why::New;
                self.open.insert(node, Open { row, why });
            }
        }
    }

    /// True when this device changed the node on the server after the feed was read: the row may be older.
    pub(super) fn may_be_old(&mut self, node: Uuid) -> bool {
        let sent = self.setup.link.lock().contains(&node);
        self.poll_again |= sent;
        sent
    }

    /// The file or folder of `entry` is on disk as the index has it, and has no change of its own.
    pub(super) fn is_clean(&self, entry: &Entry) -> bool {
        entry.state == EntryState::Synced
            && matches!(self.look(&entry.rel_path), Seen::There(stat) if matches(entry, &stat))
    }

    pub(super) fn look(&self, path: &str) -> Seen {
        look(self.setup.fs.as_ref(), &self.root, path)
    }

    pub(super) fn entry(&self, path: &str) -> Result<Option<Entry>, Stop> {
        Ok(self.setup.index.get_entry(self.pair.id, path)?)
    }

    pub(super) fn entries_of(&self, node: Uuid) -> Result<Vec<Entry>, Stop> {
        Ok(self.setup.index.find_by_node(self.pair.id, node)?)
    }

    pub(super) fn finish(&self, node: Uuid) -> Result<(), Stop> {
        Ok(self
            .setup
            .index
            .finish_rows(self.pair.id, &[node], self.read_to)?)
    }

    pub(super) fn new_entry(
        &self,
        path: &str,
        node: Uuid,
        content: Option<(Uuid, FileHash)>,
        stat: &FileStat,
    ) -> Entry {
        Entry {
            pair_id: self.pair.id,
            rel_path: path.to_owned(),
            node_id: Some(node),
            revision_id: content.map(|(revision, _)| revision),
            content_hash: content.map(|(_, hash)| hash),
            size: stat.size,
            mtime_ns: stat.mtime_ns,
            file_id: stat.id,
            state: EntryState::Synced,
            settle_until: None,
            escaped_from: None,
            staged_key: None,
            problem: None,
        }
    }

    /// The disk does not allow it now (a lock, a missing folder, no permission, no space); the row waits.
    pub(super) fn refused(&self, what: &'static str, error: &FsError) {
        tracing::debug!(pair_id = self.pair.id, what, %error, "a server change waits");
    }
}

/// A folder's own size and time say nothing about it.
pub(crate) fn matches(entry: &Entry, stat: &FileStat) -> bool {
    entry.file_id == stat.id
        && if entry.content_hash.is_some() {
            stat.kind == EntryKind::File
                && (entry.size, entry.mtime_ns) == (stat.size, stat.mtime_ns)
        } else {
            stat.kind == EntryKind::Dir
        }
}

pub(crate) fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// Where the file of `node` waits for its own row. The rules exclude the name, so nothing else touches it.
pub(super) fn aside(folder: &str, node: Uuid) -> String {
    join(folder, &format!("{TEMP_PREFIX}{node}"))
}
