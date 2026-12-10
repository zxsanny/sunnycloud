use std::collections::{BTreeSet, HashMap};
use std::io::ErrorKind;
use std::sync::{Arc, Mutex, PoisonError};

use sync_core::{
    BatchOutcome, BatchReport, BatchSink, CheckpointStore, FileSource, HashCheckpoint, HashedFile,
    SmallFile, StoreError, SyncError, UploadRequest,
};
use sync_core_proto::{BatchCommit, BatchEntry, CommitOutcome, EntryResult, FileHash};
use uuid::Uuid;

use super::changes::{Pass, Report, Seen, split};
use super::link::PairLink;
use super::outcome::{Refusal, Stop, batch_problem, refusal};
use super::server::PairServer;
use crate::local_index::{Entry, EntryState, LocalIndexStore, Problem};
use crate::platform_fs::{FileStat, FsError, PlatformFs};

/// Each file of a run is held open until its batch is committed.
const SMALL_FILES_PER_RUN: usize = 200;

const SESSION_GONE: &str = "upload_session_gone";

/// A file whose content the server does not have at this path.
struct Upload {
    /// `dirty` in the index: node and revision are those of the last synced content.
    entry: Entry,
    parent: Uuid,
    name: String,
    source: Arc<dyn FileSource>,
    hashed: HashedFile,
    /// The file as it was when it was hashed.
    seen: FileStat,
    /// The modification time of the content that was hashed.
    client_mtime: String,
}

enum Prepared {
    Upload(Box<Upload>),
    /// The content is the synced one (the echo of a download, or a touched file), or the file cannot be read.
    Nothing,
    /// Another program holds the file open.
    Locked,
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    pub(super) async fn send_files(
        &self,
        paths: Vec<String>,
        report: &mut Report,
    ) -> Result<(), Stop> {
        for run in paths.chunks(SMALL_FILES_PER_RUN) {
            let mut small = Vec::new();
            for path in run {
                match self.prepare(path).await? {
                    Prepared::Upload(upload)
                        if upload.seen.size > self.ctx.setup.small_file_max =>
                    {
                        self.send_large(*upload).await?;
                    }
                    Prepared::Upload(upload) => small.push(*upload),
                    Prepared::Locked => {
                        report.locked.insert(path.clone());
                    }
                    Prepared::Nothing => {}
                }
            }
            report.again.append(&mut self.send_small(small).await?);
        }
        Ok(())
    }

    /// Hashes the file.
    async fn prepare(&self, path: &str) -> Result<Prepared, Stop> {
        let Seen::There(seen) = self.look(path) else {
            return Ok(Prepared::Nothing);
        };
        if self
            .entry(path)?
            .is_some_and(|e| has_refused_name(&e, &seen))
        {
            return Ok(Prepared::Nothing);
        }
        let source: Arc<dyn FileSource> = match self.ctx.fs.open_for_read(&self.root, path) {
            Ok(source) => Arc::new(source),
            Err(FsError::Locked) => return Ok(Prepared::Locked),
            Err(error) => {
                if !error.is_not_found() {
                    tracing::warn!(pair_id = self.pair.id, %error, "a changed file cannot be read now");
                }
                return Ok(Prepared::Nothing);
            }
        };
        let checkpoint = HashCheckpoint {
            store: Arc::new(self.checkpoints.clone()) as Arc<dyn CheckpointStore>,
            local_key: path.to_owned(),
            commit_id: self.new_id(),
        };
        let hashed = match self
            .ctx
            .server
            .hash_file(Arc::clone(&source), checkpoint)
            .await
        {
            Ok(hashed) => hashed,
            Err(SyncError::Io {
                kind: ErrorKind::ResourceBusy,
            }) => return Ok(Prepared::Locked),
            // Changed or gone while it was read: its next hint brings it back.
            Err(SyncError::SourceChanged | SyncError::Io { .. }) => return Ok(Prepared::Nothing),
            Err(error) => return Err(error.into()),
        };
        let client_mtime = match source.identity() {
            Ok(identity) => identity.client_mtime(),
            Err(_) => return Ok(Prepared::Nothing),
        };
        let entry = {
            // The change applier may have put another file in this place meanwhile. Then this content is not what
            // the entry is about, and there is a hint for the new one.
            let _link = self.ctx.link.lock();
            if !matches!(self.look(path), Seen::There(now) if now == seen) {
                return Ok(Prepared::Nothing);
            }
            match self.claim(path, hashed.file_hash, &seen)? {
                Some(entry) => entry,
                None => return Ok(Prepared::Nothing),
            }
        };
        let Some(parent) = self.folder(split(path).0).await? else {
            self.store(&Entry {
                problem: Some(Problem::ParentGone),
                ..entry
            })?;
            return Ok(Prepared::Nothing);
        };
        Ok(Prepared::Upload(Box::new(Upload {
            name: entry.server_name().to_owned(),
            entry,
            parent,
            source,
            hashed,
            seen,
            client_mtime,
        })))
    }

    /// Marks the file `dirty` in the index; from then on no server change touches it. `None` when the content is the
    /// synced one.
    fn claim(&self, path: &str, hash: FileHash, seen: &FileStat) -> Result<Option<Entry>, Stop> {
        let known = self.entry(path)?;
        if let Some(entry) = &known
            && entry.node_id.is_some()
            && entry.content_hash == Some(hash)
        {
            self.ctx
                .index
                .finish_upload(&synced(entry.clone(), hash, seen, Some(*seen)))?;
            return Ok(None);
        }
        let mut entry = known.unwrap_or_else(|| self.new_entry(path, seen));
        // Without a node the hash is not that of synced content; it only tells a file from a folder.
        if entry.node_id.is_none() {
            entry.content_hash = Some(hash);
            (entry.size, entry.mtime_ns, entry.file_id) = (seen.size, seen.mtime_ns, seen.id);
        }
        entry.state = EntryState::Dirty;
        entry.problem = None;
        self.store(&entry)?;
        Ok(Some(entry))
    }

    async fn send_large(&self, upload: Upload) -> Result<(), Stop> {
        let Upload {
            entry,
            parent,
            name,
            source,
            hashed,
            seen,
            client_mtime,
        } = upload;
        if seen.size > self.ctx.setup.sparse_warn_bytes {
            tracing::warn!(
                pair_id = self.pair.id,
                bytes = seen.size,
                "uploading a very large file; a sparse file is sent in full"
            );
        }
        let hash = hashed.file_hash;
        let request = UploadRequest {
            local_key: entry.rel_path.clone(),
            parent,
            name,
            source,
            hashed,
            base_revision: entry.revision_id,
            client_key: self.new_id(),
            client_mtime: Some(client_mtime),
            client_meta: None,
            import_hint: false,
        };
        let store: Arc<dyn CheckpointStore> = Arc::new(self.checkpoints.clone());
        let outcome = match self.ctx.server.upload(request, store).await {
            Ok(outcome) => outcome,
            Err(error) => {
                if let Refusal::Final(problem) = refusal(error)? {
                    self.store(&Entry {
                        problem: Some(problem),
                        ..entry
                    })?;
                }
                return Ok(());
            }
        };
        let (node, revision) = match outcome {
            // After a conflict the node is the one this content went to; the copy arrives with the change feed.
            CommitOutcome::Published {
                node_id,
                revision_id,
            }
            | CommitOutcome::ConflictCopy {
                node_id,
                revision_id,
                ..
            } => (Some(node_id), Some(revision_id)),
            // The answer names only the revision. It may be of another node than the entry's, when the answer to
            // the commit of a new file was lost.
            CommitOutcome::NothingToSend { revision_id } => {
                let found = self.ctx.server.lookup_revisions(hash).await?;
                let node = found.iter().find(|r| r.revision_id == revision_id);
                let node = node.map(|r| r.node_id).or(entry.node_id);
                (node, Some(revision_id))
            }
        };
        let mut sent = self.ctx.link.lock();
        sent.extend(node);
        let now = match self.look(&entry.rel_path) {
            Seen::There(stat) => Some(stat),
            Seen::Gone | Seen::Unknown => None,
        };
        let done = Entry {
            node_id: node,
            revision_id: revision,
            ..synced(entry, hash, &seen, now)
        };
        Ok(self.ctx.index.finish_upload(&done)?)
    }

    async fn send_small(&self, uploads: Vec<Upload>) -> Result<BTreeSet<String>, Stop> {
        if uploads.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut files = Vec::with_capacity(uploads.len());
        let mut sent = HashMap::with_capacity(uploads.len());
        let mut entries = Vec::with_capacity(uploads.len());
        for upload in uploads {
            let key = self.new_id();
            let entry = Entry {
                staged_key: Some(key),
                ..upload.entry
            };
            files.push(SmallFile {
                entry: BatchEntry {
                    staged_key: key,
                    parent: upload.parent,
                    name: upload.name,
                    base_revision: entry.revision_id,
                    file_hash: upload.hashed.file_hash,
                    client_mtime: Some(upload.client_mtime),
                    client_meta: None,
                    import_hint: None,
                },
                source: upload.source,
            });
            entries.push(entry.clone());
            sent.insert(key, (entry, Some(upload.seen)));
        }
        // Before the batch record exists, so a replay after a stop finds the file of every key.
        self.ctx.index.upsert_entries(&entries)?;
        let sink = Arc::new(Results {
            fs: Arc::clone(&self.ctx.fs),
            root: Arc::clone(&self.root),
            index: Arc::clone(&self.ctx.index),
            link: Arc::clone(&self.ctx.link),
            sent,
            again: Mutex::default(),
        });
        let store: Arc<dyn CheckpointStore> = Arc::new(self.checkpoints.clone());
        let skipped = self
            .ctx
            .server
            .upload_small(files, store, Arc::clone(&sink) as Arc<dyn BatchSink>)
            .await?;
        for file in skipped {
            if let Some((entry, _)) = sink.sent.get(&file.entry.staged_key) {
                let problem = match refusal(file.error)? {
                    Refusal::Final(problem) => Some(problem),
                    Refusal::Moved => None,
                };
                self.store(&Entry {
                    staged_key: None,
                    problem,
                    ..entry.clone()
                })?;
            }
        }
        Ok(sink.again())
    }

    /// Sends every unfinished batch again exactly as it was saved, so the server answers with the first result
    /// when the commit had gone through (`client_protocol.md` §2.4). Returns the files of these batches: their
    /// content is compared with what the batch carried, and what the server lost goes into a new one.
    pub(super) async fn replay_batches(&self) -> Result<BTreeSet<String>, Stop> {
        let records = self.checkpoints.load_batches()?;
        if records.is_empty() {
            return Ok(BTreeSet::new());
        }
        let sent = self
            .ctx
            .index
            .entries_in_state(self.pair.id, EntryState::Dirty)?
            .into_iter()
            .filter_map(|entry| Some((entry.staged_key?, (entry, None))))
            .collect();
        let results = Results {
            fs: Arc::clone(&self.ctx.fs),
            root: Arc::clone(&self.root),
            index: Arc::clone(&self.ctx.index),
            link: Arc::clone(&self.ctx.link),
            sent,
            again: Mutex::default(),
        };
        for record in records {
            let commit = BatchCommit {
                commit_id: record.commit_id,
                entries: record.entries.clone(),
            };
            let outcome = match self.ctx.server.batch_commit(commit).await {
                Ok(result) => BatchOutcome::Committed(result),
                Err(SyncError::CommitIdReused) => BatchOutcome::IdReused,
                Err(error) => return Err(error.into()),
            };
            results.on_batch(BatchReport {
                commit_id: record.commit_id,
                entries: record.entries,
                outcome,
            })?;
            self.checkpoints.clear_batch(record.commit_id)?;
        }
        Ok(results.again())
    }

    pub(super) fn new_id(&self) -> Uuid {
        sc_ids::new_id(self.ctx.clock.as_ref())
    }
}

/// The server refused the name for good, and nothing changed since. Another try could only fail again.
pub(super) fn has_refused_name(entry: &Entry, stat: &FileStat) -> bool {
    entry.problem == Some(Problem::InvalidName)
        && entry.file_id == stat.id
        && (entry.content_hash.is_none()
            || (entry.size, entry.mtime_ns) == (stat.size, stat.mtime_ns))
}

/// The entry for `hash` as the file was when it was hashed; `dirty` when it looks different `now`.
fn synced(entry: Entry, hash: FileHash, seen: &FileStat, now: Option<FileStat>) -> Entry {
    Entry {
        content_hash: Some(hash),
        size: seen.size,
        mtime_ns: seen.mtime_ns,
        file_id: seen.id,
        state: if now.as_ref() == Some(seen) {
            EntryState::Synced
        } else {
            EntryState::Dirty
        },
        staged_key: None,
        problem: None,
        ..entry
    }
}

/// Stores the results of a batch before sync-core forgets it.
struct Results<F: PlatformFs> {
    fs: Arc<F>,
    root: Arc<F::Dir>,
    index: Arc<LocalIndexStore>,
    link: Arc<PairLink>,
    /// By staged key; the stat is missing in a replay, where it is not known what was sent.
    sent: HashMap<Uuid, (Entry, Option<FileStat>)>,
    again: Mutex<BTreeSet<String>>,
}

impl<F: PlatformFs> Results<F> {
    fn again(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.again.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn look_again(&self, path: &str) {
        let mut again = self.again.lock().unwrap_or_else(PoisonError::into_inner);
        again.insert(path.to_owned());
    }

    fn stored(
        &self,
        entry: &Entry,
        seen: Option<&FileStat>,
        hash: FileHash,
        result: EntryResult,
    ) -> Entry {
        let entry = entry.clone();
        match result {
            EntryResult::Committed {
                node_id,
                revision_id,
                ..
            } => {
                let entry = Entry {
                    node_id: Some(node_id),
                    revision_id: Some(revision_id),
                    ..entry
                };
                match seen {
                    Some(seen) => {
                        let now = self.fs.stat_no_follow(&self.root, &entry.rel_path).ok();
                        synced(entry, hash, seen, now)
                    }
                    None => {
                        self.look_again(&entry.rel_path);
                        Entry {
                            content_hash: Some(hash),
                            staged_key: None,
                            problem: None,
                            ..entry
                        }
                    }
                }
            }
            EntryResult::EntryError { code } => {
                let gone = code == SESSION_GONE;
                if gone {
                    self.look_again(&entry.rel_path);
                } else {
                    tracing::warn!(%code, "the server refused a file");
                }
                Entry {
                    staged_key: None,
                    problem: (!gone).then(|| batch_problem(&code)),
                    ..entry
                }
            }
        }
    }
}

impl<F: PlatformFs> BatchSink for Results<F> {
    fn on_batch(&self, report: BatchReport) -> Result<(), StoreError> {
        let mut entries = Vec::with_capacity(report.entries.len());
        let mut sent = self.link.lock();
        match report.outcome {
            BatchOutcome::Committed(result) => {
                for (item, result) in report.entries.iter().zip(result.entries) {
                    if let EntryResult::Committed { node_id, .. } = &result {
                        sent.insert(*node_id);
                    }
                    if let Some((entry, seen)) = self.sent.get(&item.staged_key) {
                        entries.push(self.stored(entry, seen.as_ref(), item.file_hash, result));
                    }
                }
            }
            BatchOutcome::IdReused => {
                tracing::error!(
                    "the server knows another batch under this id; its files are sent again"
                );
                for item in &report.entries {
                    if let Some((entry, _)) = self.sent.get(&item.staged_key) {
                        self.look_again(&entry.rel_path);
                        entries.push(Entry {
                            staged_key: None,
                            ..entry.clone()
                        });
                    }
                }
            }
        }
        self.index.upsert_entries(&entries).map_err(|error| {
            tracing::error!(%error, "the results of a batch cannot be stored");
            StoreError
        })
    }
}
