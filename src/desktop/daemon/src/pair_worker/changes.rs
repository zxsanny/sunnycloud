use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::sync::Arc;

use sc_clock::Clock;
use sc_names::{name_key, validate_name};
use sync_core::SyncError;
use sync_core_proto::NodeKind;
use uuid::Uuid;

use super::link::PairLink;
use super::outcome::{Refusal, Stop, refusal};
use super::server::PairServer;
use super::uploads::has_refused_name;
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
    pub link: Arc<PairLink>,
    pub clock: Arc<dyn Clock>,
    pub setup: WorkerSetup,
}

/// One pass over the pair. It runs on a blocking thread, so disk and index calls are made in place.
pub(super) struct Pass<F: PlatformFs, S> {
    pub ctx: Arc<Context<F, S>>,
    pub pair: Pair,
    pub root: Arc<F::Dir>,
    pub checkpoints: PairCheckpoints,
    /// Mapped folders that are gone. A new folder may be one of them.
    pub vanished: Vec<String>,
}

/// What a pass leaves for later.
#[derive(Debug, Default)]
pub(crate) struct Report {
    /// Mapped paths that are not on disk.
    pub gone: BTreeSet<String>,
    /// To be looked at again at once.
    pub again: BTreeSet<String>,
    /// Another program holds them open; to be tried again soon.
    pub locked: BTreeSet<String>,
}

/// What is at a path. Only `Gone` is ever taken for a delete.
pub(crate) enum Seen {
    There(FileStat),
    Gone,
    /// Not readable now, or reached through a link.
    Unknown,
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// `None` while the pair sends nothing (paused, without its root, or not merged yet); a rescan brings the paths back.
    pub(super) fn open(ctx: Arc<Context<F, S>>) -> Result<Option<Self>, Stop> {
        let pair_id = ctx.setup.pair_id;
        let pair = ctx.index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
        if !uploads_allowed(pair.state) || pair.merge_owed.is_some() {
            return Ok(None);
        }
        let root = Arc::new(ctx.fs.open_root(pair.local_root.as_ref())?);
        let checkpoints = PairCheckpoints::new(Arc::clone(&ctx.index), pair_id);
        Ok(Some(Self {
            ctx,
            pair,
            root,
            checkpoints,
            vanished: Vec::new(),
        }))
    }

    /// Sends creates, edits and moves. Parents sort before what is in them. `gone_before` are paths an earlier
    /// pass reported as gone whose deletes still wait.
    pub(super) async fn send_changes(
        &mut self,
        paths: &BTreeSet<String>,
        gone_before: &BTreeSet<String>,
    ) -> Result<Report, Stop> {
        let mut paths: BTreeSet<String> = &self.replay_batches().await? | paths;
        if self.pair.case_insensitive {
            paths = self.spelled(&paths);
        }
        self.vanished = self.vanished_folders(paths.union(gone_before))?;
        let mut report = Report::default();
        let mut files = Vec::new();
        for path in paths {
            let stat = match self.look(&path) {
                Seen::There(stat) => stat,
                Seen::Gone => {
                    if self.entry(&path)?.is_some() {
                        report.gone.insert(path);
                    }
                    continue;
                }
                Seen::Unknown => continue,
            };
            if stat.kind == EntryKind::Placeholder {
                self.keep_evicted(&path)?;
            }
            // Links, sockets and devices are never synced.
            if !matches!(stat.kind, EntryKind::Dir | EntryKind::File) {
                continue;
            }
            let is_mapped = |e: &Entry| e.rel_path == path;
            let mut known = self.entry(&path)?;
            if !known.as_ref().is_some_and(is_mapped) {
                // A folder that was renamed brings the entries of what is in it along.
                self.folder(split(&path).0).await?;
                known = self.entry(&path)?;
            }
            // A file and a folder took each other's place: the old one has to go first.
            if known.as_ref().is_some_and(|e| replaced(e, &stat)) {
                report.gone.insert(path);
            } else if stat.kind == EntryKind::Dir {
                self.folder(&path).await?;
            } else {
                if !known.as_ref().is_some_and(is_mapped) {
                    self.follow_file(known, &path, &stat).await?;
                }
                files.push(path);
            }
        }
        self.send_files(files, &mut report).await?;
        Ok(report)
    }

    /// The content of a synced file went to somebody's cloud. From now on the file is neither read nor deleted,
    /// here or on the server, until its content is back.
    fn keep_evicted(&self, path: &str) -> Result<(), Stop> {
        let _link = self.ctx.link.lock();
        match self.entry(path)? {
            Some(entry) if entry.state != EntryState::SkippedPlaceholder => self.store(&Entry {
                state: EntryState::SkippedPlaceholder,
                ..entry
            }),
            _ => Ok(()),
        }
    }

    /// The node of the folder at `path`: moved when it is a known one, created on the server (with its parents)
    /// when it is new. `None` when the server refused; the reason is on the entry.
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
        if let Some(node) = self.mapped_folder(path, &stat)? {
            return Ok(Some(node));
        }
        let (parent_path, on_disk) = split(path);
        let Some(parent) = Box::pin(self.folder(parent_path)).await? else {
            return Ok(None);
        };
        // It may have come along with its parent.
        if let Some(node) = self.mapped_folder(path, &stat)? {
            return Ok(Some(node));
        }
        let known = self.entry(path)?;
        // A file was here; its node has to go first.
        if known
            .as_ref()
            .is_some_and(|e| replaced(e, &stat) || has_refused_name(e, &stat))
        {
            return Ok(None);
        }
        let mut entry = self.new_entry(path, &stat);
        // The server lost the folder; it gets the name it had there, not the escaped one.
        entry.escaped_from = known
            .as_ref()
            .filter(|e| e.node_id.is_none() && e.rel_path == path)
            .and_then(|e| e.escaped_from.clone());
        let name = entry
            .escaped_from
            .clone()
            .unwrap_or_else(|| on_disk.to_owned());
        // Mapped already: only the spelling is another one.
        let origin = match known.filter(|e| e.node_id.is_some()) {
            Some(known) => Some(known),
            None => self.folder_origin(path, &stat).await?,
        };
        if let Some(origin) = origin {
            let moved = Entry {
                node_id: origin.node_id,
                state: EntryState::Synced,
                ..entry.clone()
            };
            if self.relocate(&origin, parent, &moved).await? {
                return Ok(moved.node_id);
            }
        }
        let made = match self.ctx.server.create_folder(parent, &name).await {
            Ok(node) => Ok(node.node_id),
            // Created by another device, or by this one with the answer lost.
            Err(SyncError::NameConflict) => self
                .find_folder(parent, &name)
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

    /// The node of the folder that is mapped at exactly this path.
    fn mapped_folder(&self, path: &str, stat: &FileStat) -> Result<Option<Uuid>, Stop> {
        let _link = self.ctx.link.lock();
        let Some(mut entry) = self.entry(path)? else {
            return Ok(None);
        };
        if entry.rel_path != path || entry.content_hash.is_some() || entry.node_id.is_none() {
            return Ok(None);
        }
        if entry.file_id != stat.id || entry.state != EntryState::Synced {
            entry.file_id = stat.id;
            entry.state = EntryState::Synced;
            self.store(&entry)?;
        }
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

    pub(super) fn look(&self, path: &str) -> Seen {
        look(self.ctx.fs.as_ref(), &self.root, path)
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

pub(crate) fn look<F: PlatformFs>(fs: &F, root: &F::Dir, path: &str) -> Seen {
    match fs.stat_no_follow(root, path) {
        Ok(stat) => Seen::There(stat),
        Err(error) if error.is_not_found() => Seen::Gone,
        // A parent folder was replaced by a file.
        Err(FsError::Io(error)) if error.kind() == ErrorKind::NotADirectory => Seen::Gone,
        Err(error) => {
            tracing::debug!(%error, "a path cannot be looked at; it keeps its state");
            Seen::Unknown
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
pub(crate) fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}
