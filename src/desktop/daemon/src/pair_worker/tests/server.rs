use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use sc_error::TransportKind;
use sync_core::{
    BatchOutcome, BatchRecord, BatchReport, BatchRunError, BatchSink, CheckpointStore,
    DownloadSink, FileSource, HashCheckpoint, HashedFile, SkippedFile, SmallFile, SyncError,
    UploadRequest, Verified,
};
use sync_core_proto::{
    BatchCommit, BatchResult, CommitOutcome, EntryResult, FileHash, ListingItem, ListingPage,
    NodeKind, NodeView, PageToken, RevisionRef, hash_block, rollup,
};
use uuid::Uuid;

use crate::pair_worker::PairServer;

pub const ROOT: Uuid = Uuid::from_u128(1);

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub parent: Uuid,
    pub name: String,
    /// Revision and content of a file.
    pub file: Option<(Uuid, FileHash)>,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) nodes: BTreeMap<Uuid, Node>,
    pub(super) calls: Vec<String>,
    /// The `client_mtime` of every committed file.
    file_times: Vec<(String, Option<String>)>,
    commits: HashMap<Uuid, BatchResult>,
    offline: bool,
    panics: u32,
    lose_answers: u32,
    refuse: Option<SyncError>,
    refuse_entry: Option<&'static str>,
    during_commit: Option<Box<dyn FnOnce() + Send>>,
    /// What the files of every revision hold, and the `client_mtime` of the revisions that have one.
    pub(super) contents: HashMap<FileHash, Vec<u8>>,
    pub(super) times: HashMap<Uuid, String>,
    pub(super) refuse_download: Option<SyncError>,
    pub(super) during_download: Option<Box<dyn FnOnce() + Send>>,
    pub(super) seq: u64,
}

/// An in-memory server with the rules the worker relies on: base revisions, taken names, commit receipts.
#[derive(Default)]
pub struct FakeServer {
    state: Mutex<State>,
}

impl FakeServer {
    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The state-changing calls so far, and forgets them.
    pub fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.state().calls)
    }

    pub fn file_times(&self) -> Vec<(String, Option<String>)> {
        self.state().file_times.clone()
    }

    pub fn set_offline(&self, offline: bool) {
        self.state().offline = offline;
    }

    pub fn panic_times(&self, times: u32) {
        self.state().panics = times;
    }

    /// The next commits happen, but their answers do not arrive.
    pub fn lose_answers(&self, times: u32) {
        self.state().lose_answers = times;
    }

    /// Every upload of a large file and every new folder is refused like this.
    pub fn refuse(&self, error: Option<SyncError>) {
        self.state().refuse = error;
    }

    /// Every file of a batch is refused with this code.
    pub fn refuse_entry(&self, code: Option<&'static str>) {
        self.state().refuse_entry = code;
    }

    /// Runs once while the next file is being committed.
    pub fn during_commit(&self, action: impl FnOnce() + Send + 'static) {
        self.state().during_commit = Some(Box::new(action));
    }

    pub fn node(&self, id: Uuid) -> Option<Node> {
        self.state().nodes.get(&id).cloned()
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .state()
            .nodes
            .values()
            .map(|n| n.name.clone())
            .collect();
        names.sort();
        names
    }

    pub fn add_folder(&self, parent: Uuid, name: &str) -> Uuid {
        self.state().add(parent, name, None)
    }

    pub fn add_file(&self, parent: Uuid, name: &str, data: &[u8]) -> (Uuid, Uuid) {
        let revision = Uuid::new_v4();
        let mut state = self.state();
        let file = Some((revision, state.keep(data)));
        (state.add(parent, name, file), revision)
    }

    /// Another device changes the file.
    pub fn edit(&self, node: Uuid, data: &[u8]) {
        let mut state = self.state();
        let file = Some((Uuid::new_v4(), state.keep(data)));
        state.nodes.get_mut(&node).expect("node").file = file;
    }

    /// The state for one call: fails while offline, panics when told to.
    pub(super) fn call(&self) -> Result<MutexGuard<'_, State>, SyncError> {
        let mut state = self.state();
        if state.panics > 0 {
            state.panics -= 1;
            drop(state);
            panic!("the fake server was told to panic");
        }
        if state.offline {
            return Err(SyncError::Transport(TransportKind::Connect));
        }
        Ok(state)
    }
}

impl State {
    fn keep(&mut self, data: &[u8]) -> FileHash {
        let hash = hash_of(data).file_hash;
        self.contents.insert(hash, data.to_vec());
        hash
    }

    fn add(&mut self, parent: Uuid, name: &str, file: Option<(Uuid, FileHash)>) -> Uuid {
        let id = Uuid::new_v4();
        let name = name.to_owned();
        self.nodes.insert(id, Node { parent, name, file });
        id
    }

    fn child(&self, parent: Uuid, name: &str) -> Option<Uuid> {
        self.nodes
            .iter()
            .find(|(_, n)| n.parent == parent && key(&n.name) == key(name))
            .map(|(id, _)| *id)
    }

    /// Commits one file; returns node, revision and the conflict copy.
    fn commit(
        &mut self,
        parent: Uuid,
        name: &str,
        base: Option<Uuid>,
        hash: FileHash,
    ) -> (Uuid, Uuid, Option<Uuid>) {
        if let Some(action) = self.during_commit.take() {
            action();
        }
        let revision = Uuid::new_v4();
        // An existing file is found by its base revision, whatever it is called.
        let based = self.nodes.iter().find(|(_, n)| {
            let current = n.file.map(|(revision, _)| revision);
            base.is_some() && current == base
        });
        let based = based.map(|(id, _)| *id);
        let Some(node) = based.or_else(|| self.child(parent, name)) else {
            return (
                self.add(parent, name, Some((revision, hash))),
                revision,
                None,
            );
        };
        let old = self.nodes[&node].file;
        if base.is_none() {
            let copy = self.add(
                parent,
                &format!("{name} (conflict)"),
                Some((revision, hash)),
            );
            return (copy, revision, Some(copy));
        }
        self.nodes.get_mut(&node).expect("node").file = Some((revision, hash));
        let copy = (old.map(|(r, _)| r) != base)
            .then(|| self.add(parent, &format!("{name} (conflict)"), old));
        (node, revision, copy)
    }

    fn lose_answer(&mut self) -> Result<(), SyncError> {
        if self.lose_answers > 0 {
            self.lose_answers -= 1;
            return Err(SyncError::Transport(TransportKind::Timeout));
        }
        Ok(())
    }
}

/// As on the real server, names that differ only in case are the same name.
fn key(name: &str) -> sc_names::NameKey {
    sc_names::name_key(&sc_names::validate_name(name).expect("a name"))
}

fn view(id: Uuid, node: &Node) -> NodeView {
    NodeView {
        node_id: id,
        parent_id: Some(node.parent),
        kind: NodeKind::Folder,
        name: node.name.clone(),
        current_revision: None,
    }
}

pub fn hash_of(data: &[u8]) -> HashedFile {
    let block_hashes: Vec<_> = data
        .chunks(sync_core_proto::BLOCK_SIZE)
        .map(|block| hash_block(block).expect("a block"))
        .collect();
    HashedFile {
        file_hash: rollup(&block_hashes),
        block_hashes,
    }
}

impl PairServer for FakeServer {
    async fn list_children(
        &self,
        node: Uuid,
        _after: Option<PageToken>,
    ) -> Result<ListingPage, SyncError> {
        let state = self.call()?;
        if node != ROOT && !state.nodes.contains_key(&node) {
            return Err(SyncError::NotFound);
        }
        let items = state
            .nodes
            .iter()
            .filter(|(_, n)| n.parent == node)
            .map(|(id, n)| ListingItem {
                node_id: *id,
                parent_id: Some(node),
                kind: if n.file.is_some() {
                    NodeKind::File
                } else {
                    NodeKind::Folder
                },
                name: n.name.clone(),
                current_revision: n.file.map(|f| f.0),
                content_hash: n.file.map(|f| f.1),
            })
            .collect();
        Ok(ListingPage { items, next: None })
    }

    async fn create_folder(&self, parent: Uuid, name: &str) -> Result<NodeView, SyncError> {
        let mut state = self.call()?;
        state.calls.push(format!("create_folder {name}"));
        if let Some(error) = state.refuse.clone() {
            return Err(error);
        }
        if state.child(parent, name).is_some() {
            return Err(SyncError::NameConflict);
        }
        let id = state.add(parent, name, None);
        state.lose_answer()?;
        Ok(view(id, &state.nodes[&id]))
    }

    async fn move_node(&self, node: Uuid, parent: Uuid, name: &str) -> Result<NodeView, SyncError> {
        let mut state = self.call()?;
        state.calls.push(format!("move {name}"));
        if state.child(parent, name).is_some_and(|other| other != node) {
            return Err(SyncError::NameConflict);
        }
        let moved = state.nodes.get_mut(&node).ok_or(SyncError::NotFound)?;
        (moved.parent, moved.name) = (parent, name.to_owned());
        Ok(view(node, moved))
    }

    async fn delete_node(&self, node: Uuid, base: Option<Uuid>) -> Result<(), SyncError> {
        let mut state = self.call()?;
        let found = state.nodes.get(&node).cloned().ok_or(SyncError::NotFound)?;
        let based = if base.is_some() {
            "with base"
        } else {
            "without base"
        };
        state.calls.push(format!("delete {} {based}", found.name));
        if let (Some((current, _)), Some(base)) = (found.file, base)
            && current != base
        {
            return Err(SyncError::EditedSince {
                current: Some(current),
            });
        }
        state.nodes.remove(&node);
        Ok(())
    }

    async fn lookup_revisions(&self, hash: FileHash) -> Result<Vec<RevisionRef>, SyncError> {
        let state = self.call()?;
        Ok(state
            .nodes
            .iter()
            .filter_map(|(id, n)| {
                let (revision_id, content_hash) = n.file.filter(|f| f.1 == hash)?;
                Some(RevisionRef {
                    revision_id,
                    node_id: *id,
                    content_hash,
                    client_meta: None,
                })
            })
            .collect())
    }

    /// Local work, so it also runs offline.
    async fn hash_file(
        &self,
        source: Arc<dyn FileSource>,
        _checkpoint: HashCheckpoint,
    ) -> Result<HashedFile, SyncError> {
        Ok(hash_of(&read(source.as_ref())))
    }

    async fn download(
        &self,
        revision: RevisionRef,
        sink: Arc<dyn DownloadSink>,
    ) -> Result<Verified, SyncError> {
        self.send_content(&revision, sink.as_ref())
    }

    async fn upload(
        &self,
        request: UploadRequest,
        checkpoints: Arc<dyn CheckpointStore>,
    ) -> Result<CommitOutcome, SyncError> {
        checkpoints
            .load(&request.local_key)
            .expect("the checkpoint store works");
        let mut state = self.call()?;
        state.calls.push(format!("upload {}", request.name));
        if let Some(error) = state.refuse.clone() {
            return Err(error);
        }
        let hash = request.hashed.file_hash;
        if let Some(node) = state.child(request.parent, &request.name)
            && let Some((revision_id, current)) = state.nodes[&node].file
            && current == hash
        {
            return Ok(CommitOutcome::NothingToSend { revision_id });
        }
        state.keep(&read(request.source.as_ref()));
        state
            .file_times
            .push((request.name.clone(), request.client_mtime.clone()));
        let (node_id, revision_id, copy) =
            state.commit(request.parent, &request.name, request.base_revision, hash);
        state
            .times
            .extend(request.client_mtime.map(|time| (revision_id, time)));
        state.lose_answer()?;
        Ok(match copy {
            Some(copy_node_id) => CommitOutcome::ConflictCopy {
                node_id,
                revision_id,
                copy_node_id,
            },
            None => CommitOutcome::Published {
                node_id,
                revision_id,
            },
        })
    }

    /// What sync-core does: record first, then the bytes, the commit, the sink, and the record goes.
    async fn upload_small(
        &self,
        files: Vec<SmallFile>,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> Result<Vec<SkippedFile>, BatchRunError> {
        let entries: Vec<_> = files.iter().map(|f| f.entry.clone()).collect();
        let commit_id = Uuid::new_v4();
        checkpoints.save_batch(BatchRecord {
            commit_id,
            entries: entries.clone(),
        })?;
        for file in &files {
            let mut state = self.call()?;
            let hash = state.keep(&read(file.source.as_ref()));
            assert_eq!(hash, file.entry.file_hash, "staged bytes match the entry");
            state.calls.push(format!("stage {}", file.entry.name));
        }
        let commit = BatchCommit {
            commit_id,
            entries: entries.clone(),
        };
        let result = self.commit_batch(commit)?;
        sink.on_batch(BatchReport {
            commit_id,
            entries,
            outcome: BatchOutcome::Committed(result),
        })?;
        checkpoints.clear_batch(commit_id)?;
        Ok(Vec::new())
    }

    async fn resume_batches(
        &self,
        checkpoints: Arc<dyn CheckpointStore>,
        sink: Arc<dyn BatchSink>,
    ) -> Result<(), BatchRunError> {
        for BatchRecord { commit_id, entries } in checkpoints.load_batches()? {
            let commit = BatchCommit {
                commit_id,
                entries: entries.clone(),
            };
            let result = self.commit_batch(commit)?;
            sink.on_batch(BatchReport {
                commit_id,
                entries,
                outcome: BatchOutcome::Committed(result),
            })?;
            checkpoints.clear_batch(commit_id)?;
        }
        Ok(())
    }
}

impl FakeServer {
    fn commit_batch(&self, commit: BatchCommit) -> Result<BatchResult, SyncError> {
        let mut state = self.call()?;
        if let Some(known) = state.commits.get(&commit.commit_id) {
            return Ok(known.clone());
        }
        let staged: Vec<bool> = commit
            .entries
            .iter()
            .map(|e| state.calls.contains(&format!("stage {}", e.name)))
            .collect();
        let refused = state.refuse_entry;
        let mut entries = Vec::new();
        for (entry, staged) in commit.entries.iter().zip(staged) {
            let code = refused.or((!staged).then_some("upload_session_gone"));
            entries.push(match code {
                Some(code) => EntryResult::EntryError { code: code.into() },
                None => {
                    state
                        .file_times
                        .push((entry.name.clone(), entry.client_mtime.clone()));
                    let (node_id, revision_id, conflict_copy) = state.commit(
                        entry.parent,
                        &entry.name,
                        entry.base_revision,
                        entry.file_hash,
                    );
                    let time = entry.client_mtime.clone();
                    state.times.extend(time.map(|time| (revision_id, time)));
                    EntryResult::Committed {
                        node_id,
                        revision_id,
                        conflict_copy,
                    }
                }
            });
        }
        state.calls.push(format!("commit {}", commit.entries.len()));
        let result = BatchResult { entries };
        state.commits.insert(commit.commit_id, result.clone());
        state.lose_answer()?;
        Ok(result)
    }
}

fn read(source: &dyn FileSource) -> Vec<u8> {
    let len = source.len().expect("len");
    source
        .read_at(0, u32::try_from(len).expect("small"))
        .expect("read")
        .to_vec()
}
