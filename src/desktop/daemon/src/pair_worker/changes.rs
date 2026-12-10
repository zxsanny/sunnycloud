use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::sync::Arc;

use sc_clock::Clock;
use sc_names::{name_key, validate_name};
use sync_core::SyncError;
use sync_core_proto::NodeKind;
use uuid::Uuid;

use super::outcome::{Refusal, Stop, refusal};
use super::server::PairServer;
use super::worker::WorkerSetup;
use crate::delete_guard::{DeleteGuard, uploads_allowed};
use crate::local_index::{Entry, EntryState, LocalIndexStore, Pair, PairCheckpoints};
use crate::platform_fs::{EntryKind, FileStat, FsError, PlatformFs};

/// What every pass of a pair works with.
pub(super) struct Context<F, S> {
    pub fs: Arc<F>,
    pub server: Arc<S>,
    pub index: Arc<LocalIndexStore>,
    pub guard: Arc<DeleteGuard>,
    pub clock: Arc<dyn Clock>,
    pub setup: WorkerSetup,
}

/// One pass over the pair. It runs on a blocking thread, so disk and index calls are made in place.
pub(super) struct Pass<F: PlatformFs, S> {
    pub ctx: Arc<Context<F, S>>,
    pub pair: Pair,
    pub root: Arc<F::Dir>,
    pub checkpoints: PairCheckpoints,
}

/// What a pass leaves for later.
#[derive(Debug, Default)]
pub(super) struct Report {
    /// Mapped paths that are not on disk.
    pub gone: BTreeSet<String>,
    /// To be looked at again at once.
    pub again: BTreeSet<String>,
}

/// What is at a path. Only `Gone` is ever taken for a delete.
pub(super) enum Seen {
    There(FileStat),
    Gone,
    /// Not readable now, or reached through a link.
    Unknown,
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// `None` while the pair sends nothing (paused, or its root is missing); a rescan brings the paths back.
    pub(super) fn open(ctx: Arc<Context<F, S>>) -> Result<Option<Self>, Stop> {
        let pair_id = ctx.setup.pair_id;
        let pair = ctx.index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
        if !uploads_allowed(pair.state) {
            return Ok(None);
        }
        let root = Arc::new(ctx.fs.open_root(pair.local_root.as_ref())?);
        let checkpoints = PairCheckpoints::new(Arc::clone(&ctx.index), pair_id);
        Ok(Some(Self {
            ctx,
            pair,
            root,
            checkpoints,
        }))
    }

    /// Sends creates, edits and moves. Parents sort before what is in them.
    pub(super) async fn send_changes(&self, paths: &BTreeSet<String>) -> Result<Report, Stop> {
        let replayed = self.replay_batches().await?;
        let mut report = Report::default();
        let mut files = Vec::new();
        for path in paths.union(&replayed) {
            let known = self.entry(path)?;
            let stat = match self.look(path) {
                Seen::There(stat) => stat,
                Seen::Gone => {
                    if known.is_some() {
                        report.gone.insert(path.clone());
                    }
                    continue;
                }
                Seen::Unknown => continue,
            };
            // A file and a folder took each other's place: the old one has to go first.
            if known.as_ref().is_some_and(|e| replaced(e, &stat)) {
                report.gone.insert(path.clone());
                continue;
            }
            match stat.kind {
                EntryKind::Dir => {
                    self.folder(path).await?;
                }
                EntryKind::File => {
                    if known.is_none() {
                        self.follow_move(path, &stat).await?;
                    }
                    files.push(path.clone());
                }
                // Links, sockets and devices are never synced.
                _ => {}
            }
        }
        report.again = self.send_files(files).await?;
        Ok(report)
    }

    /// The node of the folder at `path`, created on the server (with its parents) when it is new. `None` when
    /// the server refused; the reason is on the entry.
    pub(super) async fn folder(&self, path: &str) -> Result<Option<Uuid>, Stop> {
        if path.is_empty() {
            return Ok(Some(self.pair.server_node_id));
        }
        let Seen::There(stat) = self.look(path) else {
            return Ok(None);
        };
        if stat.kind != EntryKind::Dir {
            return Ok(None);
        }
        if let Some(mut entry) = self.entry(path)? {
            // A file was here; its node has to go first.
            if entry.content_hash.is_some() {
                return Ok(None);
            }
            if entry.node_id.is_some() {
                if entry.file_id != stat.id || entry.state != EntryState::Synced {
                    entry.file_id = stat.id;
                    entry.state = EntryState::Synced;
                    self.store(&entry)?;
                }
                return Ok(entry.node_id);
            }
        }
        let (parent_path, name) = split(path);
        let Some(parent) = Box::pin(self.folder(parent_path)).await? else {
            return Ok(None);
        };
        let mut entry = self.new_entry(path, &stat);
        let made = match self.ctx.server.create_folder(parent, name).await {
            Ok(node) => Ok(node.node_id),
            // Created by another device, or by this one with the answer lost.
            Err(SyncError::NameConflict) => self
                .find_folder(parent, name)
                .await?
                .ok_or(SyncError::NameConflict),
            Err(error) => Err(error),
        };
        match made {
            Ok(node) => {
                entry.node_id = Some(node);
                entry.state = EntryState::Synced;
            }
            Err(error) => match refusal(error)? {
                Refusal::Final(problem) => entry.problem = Some(problem),
                Refusal::Moved => {}
            },
        }
        self.store(&entry)?;
        Ok(entry.node_id)
    }

    async fn find_folder(&self, parent: Uuid, name: &str) -> Result<Option<Uuid>, Stop> {
        let key = |name: &str| validate_name(name).ok().map(|name| name_key(&name));
        let Some(wanted) = key(name) else {
            return Ok(None);
        };
        let mut after = None;
        loop {
            let page = self.ctx.server.list_children(parent, after).await?;
            let found = page.items.iter().find(|item| {
                item.kind == NodeKind::Folder && key(&item.name).as_ref() == Some(&wanted)
            });
            if let Some(found) = found {
                return Ok(Some(found.node_id));
            }
            match page.next {
                Some(next) => after = Some(next),
                None => return Ok(None),
            }
        }
    }

    /// A known file that is at `path` now and no longer where it was is moved on the server, with no upload.
    /// Its content is compared afterwards like that of any other file. Linux gives the id of a deleted file to the
    /// next new one, so size and time have to match as well: a share link must not end at another file.
    async fn follow_move(&self, path: &str, stat: &FileStat) -> Result<(), Stop> {
        let mut origin = None;
        for entry in self.ctx.index.find_by_file_id(self.pair.id, stat.id)? {
            if entry.node_id.is_some()
                && entry.content_hash.is_some()
                && (entry.size, entry.mtime_ns) == (stat.size, stat.mtime_ns)
                && matches!(self.look(&entry.rel_path), Seen::Gone)
            {
                origin = Some(entry);
                break;
            }
        }
        let Some(origin) = origin else {
            return Ok(());
        };
        let Some(node) = origin.node_id else {
            return Ok(());
        };
        let (parent_path, name) = split(path);
        let Some(parent) = self.folder(parent_path).await? else {
            return Ok(());
        };
        let mut moved = Entry {
            rel_path: path.to_owned(),
            problem: None,
            ..origin.clone()
        };
        match self.ctx.server.move_node(node, parent, name).await {
            Ok(_) => {}
            // Gone on the server as well: the file is sent as a new one.
            Err(SyncError::NotFound) => {
                moved.node_id = None;
                moved.revision_id = None;
                moved.state = EntryState::Dirty;
            }
            // The path stays unmapped and is sent as a new file; the old one becomes a delete.
            Err(error) => {
                refusal(error)?;
                return Ok(());
            }
        }
        self.ctx
            .index
            .replace_entry(self.pair.id, &origin.rel_path, Some(&moved))?;
        Ok(())
    }

    pub(super) fn look(&self, path: &str) -> Seen {
        match self.ctx.fs.stat_no_follow(&self.root, path) {
            Ok(stat) => Seen::There(stat),
            Err(error) if error.is_not_found() => Seen::Gone,
            // A parent folder was replaced by a file.
            Err(FsError::Io(error)) if error.kind() == ErrorKind::NotADirectory => Seen::Gone,
            Err(error) => {
                tracing::debug!(pair_id = self.pair.id, %error, "a path cannot be looked at; it keeps its state");
                Seen::Unknown
            }
        }
    }

    pub(super) fn entry(&self, path: &str) -> Result<Option<Entry>, Stop> {
        Ok(self.ctx.index.get_entry(self.pair.id, path)?)
    }

    pub(super) fn store(&self, entry: &Entry) -> Result<(), Stop> {
        Ok(self.ctx.index.upsert_entries(std::slice::from_ref(entry))?)
    }

    pub(super) fn new_entry(&self, path: &str, stat: &FileStat) -> Entry {
        Entry {
            pair_id: self.pair.id,
            rel_path: path.to_owned(),
            node_id: None,
            revision_id: None,
            content_hash: None,
            size: stat.size,
            mtime_ns: stat.mtime_ns,
            file_id: stat.id,
            state: EntryState::Dirty,
            settle_until: None,
            escaped_from: None,
            staged_key: None,
            problem: None,
        }
    }
}

/// A file is where the folder of `entry` was, or the other way round.
pub(super) fn replaced(entry: &Entry, stat: &FileStat) -> bool {
    match stat.kind {
        EntryKind::Dir => entry.content_hash.is_some(),
        EntryKind::File => entry.content_hash.is_none(),
        _ => false,
    }
}

/// The parent's path (empty for the pair root) and the name.
pub(super) fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}
