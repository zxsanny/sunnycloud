//! Compares the local folder of a pair with the whole server folder (14 §5 step 8): when the pair is new, when the
//! index was lost, and when the feed cannot say what changed (a restored server, a device away for too long).
//!
//! Nothing is transferred or deleted here. The server folder is listed as a whole ([`tree`]) before anything is
//! decided. What the index knows is matched by node ([`known`]), so a file that was renamed elsewhere is not sent
//! again under its old name; the rest is matched by name, and a file with the same content is linked without sending
//! a byte ([`by_name`]). What is left is done by the others: the change applier gets a row for everything that is not
//! in its place, and the pair worker finds what the server does not have. A file that differs is uploaded first, the
//! server names the conflict copy, and only then its row can take the place.
//!
//! Every link is stored at once, so a merge that was stopped does not hash those files again.

mod by_name;
mod known;
#[cfg(test)]
mod tests;
mod tree;

use std::sync::Arc;

use sync_core_proto::{ListingItem, NodeKind};
use tokio::runtime::Handle;
use uuid::Uuid;

use crate::change_applier::{ApplierSetup, live_row, settle_writes};
use crate::delete_guard::{RootCheck, uploads_allowed};
use crate::local_changes::Rules;
use crate::local_index::{Entry, KeptRow, MergeKind, Pair};
use crate::pair_worker::{PairServer, Run, Seen, Stop, look, split};
use crate::platform_fs::PlatformFs;
use tree::{Listed, Tree};

/// Does the merge a pair owes. It shares its setup with the change applier of the pair.
pub struct FirstSyncMerger<F, S> {
    setup: Arc<ApplierSetup<F, S>>,
}

impl<F: PlatformFs + 'static, S: PairServer> FirstSyncMerger<F, S> {
    pub fn new(setup: Arc<ApplierSetup<F, S>>) -> Self {
        Self { setup }
    }

    /// False when the pair owes no merge, or cannot be merged now because it is paused or without its root; then it
    /// keeps owing it. An error changes nothing for good either: the next call starts again.
    ///
    /// After true the feed has to be read to its end before anything is applied, and the pair needs a rescan: it
    /// finds what has to be uploaded.
    pub async fn merge(&self, run: Run) -> Result<bool, Stop> {
        let (setup, runtime) = (Arc::clone(&self.setup), Handle::current());
        // On a blocking thread, so disk and index calls are made in place.
        tokio::task::spawn_blocking(move || {
            let _run = run;
            runtime.block_on(merge(&setup))
        })
        .await?
    }
}

struct Merge<'a, F: PlatformFs, S> {
    setup: &'a ApplierSetup<F, S>,
    pair: Pair,
    kind: MergeKind,
    root: F::Dir,
    rules: Rules,
}

async fn merge<F: PlatformFs, S: PairServer>(setup: &ApplierSetup<F, S>) -> Result<bool, Stop> {
    let _turn = setup.link.turn().await;
    let Some(merge) = Merge::open(setup)? else {
        return Ok(false);
    };
    sync_core::bench::mark("merge.start");
    setup.index.start_merge(setup.pair_id)?;
    let tree = Tree::list(
        setup.server.as_ref(),
        merge.pair.server_node_id,
        &merge.rules,
    )
    .await?;
    sync_core::bench::mark("merge.listed");
    let mut rows = merge.known(&tree).await?;
    merge.by_name(&tree).await?;
    rows.extend(merge.rows(tree)?);
    setup.index.finish_merge(setup.pair_id, &rows)?;
    sync_core::bench::mark("merge.end");
    tracing::info!(
        pair_id = setup.pair_id,
        kind = ?merge.kind,
        to_apply = rows.len(),
        "the pair was compared with the server"
    );
    Ok(true)
}

impl<'a, F: PlatformFs, S: PairServer> Merge<'a, F, S> {
    fn open(setup: &'a ApplierSetup<F, S>) -> Result<Option<Self>, Stop> {
        let pair_id = setup.pair_id;
        let pair = setup.index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
        let Some(kind) = pair.merge_owed else {
            return Ok(None);
        };
        if setup.guard.check_root(setup.fs.as_ref(), pair_id)? != RootCheck::Healthy {
            return Ok(None);
        }
        // The check above can bring a missing root back.
        let pair = setup.index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
        if !uploads_allowed(pair.state) {
            return Ok(None);
        }
        let rules = match Rules::parse(&pair.rules, pair.case_insensitive) {
            Ok(rules) => rules,
            Err(error) => {
                tracing::error!(pair_id, %error, "stored rules; the pair is not merged");
                return Ok(None);
            }
        };
        let root = setup.fs.open_root(pair.local_root.as_ref())?;
        {
            let _link = setup.link.lock();
            settle_writes(setup, &root)?;
        }
        Ok(Some(Self {
            setup,
            pair,
            kind,
            root,
            rules,
        }))
    }

    /// Everything the server has that is not in its place here.
    fn rows(&self, tree: Tree) -> Result<Vec<KeptRow>, Stop> {
        let mut rows = Vec::new();
        for (seq, Listed { parent, item }) in (1..).zip(tree.into_items()) {
            if !self.is_in_place(parent, &item)? {
                rows.push(KeptRow {
                    item: live_row(item, parent, seq),
                    relist: false,
                });
            }
        }
        Ok(rows)
    }

    fn is_in_place(&self, parent: Uuid, item: &ListingItem) -> Result<bool, Stop> {
        let entries = self.entries_of(item.node_id)?;
        if entries.is_empty() {
            return Ok(false);
        }
        let folders = self.folders_of(parent)?;
        Ok(entries.iter().any(|entry| {
            folders.iter().any(|f| f == split(&entry.rel_path).0)
                && entry.server_name() == item.name
                && (item.kind == NodeKind::Folder || entry.revision_id == item.current_revision)
        }))
    }

    /// The local folders that stand for `node`.
    fn folders_of(&self, node: Uuid) -> Result<Vec<String>, Stop> {
        if node == self.pair.server_node_id {
            return Ok(vec![String::new()]);
        }
        let entries = self.entries_of(node)?.into_iter();
        Ok(entries.map(|e| e.rel_path).collect())
    }

    fn entries_of(&self, node: Uuid) -> Result<Vec<Entry>, Stop> {
        Ok(self.setup.index.find_by_node(self.pair.id, node)?)
    }

    fn look(&self, path: &str) -> Seen {
        look(self.setup.fs.as_ref(), &self.root, path)
    }
}
