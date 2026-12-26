//! A stateful account behind the scripted fixture: staged rows, the shared staged cap, batch receipts.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sc_error::ErrorCode;
use serde::Deserialize;
use serde_json::{Value, json};
use sync_core_proto::{
    BatchResult, EntryResult, FileHash, ListingItem, ListingPage, NodeKind, PageToken, hash_block,
    rollup,
};
use tokio::sync::Notify;
use uuid::Uuid;

use super::{Event, Timeline};
use crate::connect_support::valid_info;
use crate::support::{Answer, LoggedRequest, Route, Script};

/// `POST /api/v1/commits:batch` as the server reads it (`api_v1_surface.md` § Commits): an unknown member,
/// a missing one or a wrong type is refused, as the server answers 400 `invalid_request` for it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WireCommit {
    pub commit_id: Uuid,
    pub entries: Vec<WireEntry>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WireEntry {
    pub staged_key: Uuid,
    pub parent_id: Uuid,
    pub name: String,
    #[serde(default)]
    pub base_revision: Option<Uuid>,
    #[serde(default)]
    pub client_mtime: Option<String>,
    #[serde(default)]
    pub client_meta: Option<Value>,
    #[serde(default)]
    pub import_hint: Option<bool>,
}

#[derive(Clone, Copy)]
pub struct FakeConfig {
    pub batch_max_entries: usize,
    /// Advertised in `server-info` and enforced: staged rows of every device together never pass it.
    pub max_staged_per_account: usize,
    /// Rows other devices hold and never commit.
    pub other_staged: usize,
}

impl Default for FakeConfig {
    fn default() -> Self {
        Self {
            batch_max_entries: 500,
            max_staged_per_account: 1000,
            other_staged: 0,
        }
    }
}

#[derive(Default)]
struct State {
    staged: HashMap<Uuid, FileHash>,
    /// By staged key, which is also node and revision: every file a commit published, with its folder.
    files: BTreeMap<Uuid, (Uuid, String, FileHash)>,
    refuse_listing: Option<ErrorCode>,
    publications: HashMap<Uuid, u32>,
    receipts: HashMap<Uuid, (WireCommit, BatchResult)>,
    applied: u32,
    replayed: u32,
    stage_requests: usize,
    cap_refusals: usize,
    bad_hash: u32,
    max_ours: usize,
    max_batch: usize,
    kill_after_stagings: Option<(usize, Arc<Notify>)>,
    kill_after_commit: Option<(Arc<Notify>, Duration)>,
}

pub struct Fake {
    config: FakeConfig,
    timeline: Timeline,
    state: Mutex<State>,
}

impl Fake {
    pub fn new(config: FakeConfig, timeline: &Timeline) -> Arc<Self> {
        Arc::new(Self {
            config,
            timeline: timeline.clone(),
            state: Mutex::new(State::default()),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The routes this fake answers: `server-info`, the staged `PUT`, the batch commit and the listing of a folder.
    pub fn script(self: &Arc<Self>) -> Script {
        let mut info = valid_info();
        info["batch_max_entries"] = json!(self.config.batch_max_entries);
        info["max_staged_per_account"] = json!(self.config.max_staged_per_account);
        let stage = Arc::clone(self);
        let commit = Arc::clone(self);
        let list = Arc::clone(self);
        Script::new()
            .always(Route::ServerInfo, Answer::json(200, &info))
            .respond(Route::StagedUpload, move |request| stage.stage(request))
            .respond(Route::BatchCommit, move |request| commit.commit(request))
            .respond(Route::ListChildren, move |request| list.list(request))
    }

    /// As after `commit_receipt_ttl`: a repeated commit is a new one.
    pub fn expire_receipts(&self) {
        self.state().receipts.clear();
    }

    pub fn refuse_listing(&self, code: Option<ErrorCode>) {
        self.state().refuse_listing = code;
    }

    /// Another device removed the file, or replaced its content.
    pub fn remove(&self, key: Uuid) {
        self.state().files.remove(&key);
    }

    pub fn replace(&self, key: Uuid, content: FileHash) {
        self.state().files.get_mut(&key).expect("a file").2 = content;
    }

    /// Pages of 100.
    fn list(&self, request: &LoggedRequest) -> Answer {
        let state = self.state();
        if let Some(code) = state.refuse_listing {
            return Answer::problem(code);
        }
        let (path, start) = match request.target.split_once("?after=") {
            Some((path, after)) => (path, after.parse().expect("a page")),
            None => (request.target.as_str(), 0),
        };
        let folder: Uuid = path
            .split('/')
            .nth_back(1)
            .and_then(|segment| segment.parse().ok())
            .expect("the listing carries a UUID");
        let mut items: Vec<_> = state
            .files
            .iter()
            .filter(|(_, (parent, ..))| *parent == folder)
            .skip(start)
            .map(|(key, (_, name, content))| ListingItem {
                node_id: *key,
                parent_id: Some(folder),
                kind: NodeKind::File,
                name: name.clone(),
                current_revision: Some(*key),
                content_hash: Some(*content),
            })
            .collect();
        let next = (items.len() > 100).then(|| PageToken((start + 100).to_string()));
        items.truncate(100);
        Answer::json(200, &ListingPage { items, next })
    }

    /// Notifies once the fake holds `count` new staged rows.
    pub fn notify_after_stagings(&self, count: usize) -> Arc<Notify> {
        let notify = Arc::new(Notify::new());
        self.state().kill_after_stagings = Some((count, Arc::clone(&notify)));
        notify
    }

    /// Notifies when a first-time batch commit was applied and delays that answer by `delay`.
    pub fn notify_after_commit(&self, delay: Duration) -> Arc<Notify> {
        let notify = Arc::new(Notify::new());
        self.state().kill_after_commit = Some((Arc::clone(&notify), delay));
        notify
    }

    fn stage(&self, request: &LoggedRequest) -> Answer {
        let key = request
            .target
            .rsplit('/')
            .next()
            .and_then(|segment| segment.parse::<Uuid>().ok())
            .expect("the staged route carries a UUID");
        self.timeline.push(Event::Stage(key));
        let mut state = self.state();
        state.stage_requests += 1;
        let sent = request.header("x-blake3").unwrap_or_default();
        let actual = hash_block(&request.body).expect("a small body is one block");
        if sent != actual.to_string() {
            state.bad_hash += 1;
            return Answer::problem_with("hash_mismatch", 422, "Hash mismatch");
        }
        if !state.staged.contains_key(&key) {
            if self.config.other_staged + state.staged.len() >= self.config.max_staged_per_account {
                state.cap_refusals += 1;
                return Answer::problem(ErrorCode::StagedCapReached);
            }
            state.staged.insert(key, rollup(&[actual]));
            state.max_ours = state.max_ours.max(state.staged.len());
            if let Some((count, notify)) = &state.kill_after_stagings
                && state.staged.len() == *count
            {
                notify.notify_one();
            }
        }
        Answer::json(
            200,
            &json!({ "staged_key": key, "size": request.body.len() }),
        )
    }

    fn commit(&self, request: &LoggedRequest) -> Answer {
        let commit: WireCommit = match serde_json::from_slice(&request.body) {
            Ok(commit) => commit,
            Err(_) => return Answer::problem(ErrorCode::InvalidRequest),
        };
        self.timeline.push(Event::Commit(commit.commit_id));
        let mut state = self.state();
        if commit.entries.len() > self.config.batch_max_entries {
            return Answer::problem(ErrorCode::BatchTooLarge);
        }
        state.max_batch = state.max_batch.max(commit.entries.len());
        if let Some((stored_request, stored)) = state.receipts.get(&commit.commit_id) {
            if *stored_request != commit {
                return Answer::problem(ErrorCode::CommitIdReused);
            }
            let stored = stored.clone();
            state.replayed += 1;
            return Answer::json(200, &stored);
        }
        let mut results = Vec::with_capacity(commit.entries.len());
        for entry in &commit.entries {
            if let Some(content) = state.staged.remove(&entry.staged_key) {
                let file = (entry.parent_id, entry.name.clone(), content);
                state.files.insert(entry.staged_key, file);
                *state.publications.entry(entry.staged_key).or_default() += 1;
                results.push(EntryResult::Committed {
                    node_id: entry.staged_key,
                    revision_id: entry.staged_key,
                    conflict_copy: None,
                });
            } else {
                results.push(EntryResult::EntryError {
                    code: ErrorCode::UploadSessionGone.as_str().to_owned(),
                });
            }
        }
        let result = BatchResult { entries: results };
        state.applied += 1;
        state
            .receipts
            .insert(commit.commit_id, (commit, result.clone()));
        let answer = Answer::json(200, &result);
        match &state.kill_after_commit {
            Some((notify, delay)) => {
                notify.notify_one();
                answer.delay(*delay)
            }
            None => answer,
        }
    }

    pub fn file_count(&self) -> usize {
        self.state().files.len()
    }

    /// Keys published more than once.
    pub fn duplicates(&self) -> Vec<Uuid> {
        self.state()
            .publications
            .iter()
            .filter(|(_, times)| **times > 1)
            .map(|(key, _)| *key)
            .collect()
    }

    pub fn staged_count(&self) -> usize {
        self.state().staged.len()
    }

    /// Batches applied for the first time.
    pub fn applied(&self) -> u32 {
        self.state().applied
    }

    /// Commits answered from a stored receipt.
    pub fn replayed(&self) -> u32 {
        self.state().replayed
    }

    pub fn stage_requests(&self) -> usize {
        self.state().stage_requests
    }

    pub fn cap_refusals(&self) -> usize {
        self.state().cap_refusals
    }

    pub fn bad_hash(&self) -> u32 {
        self.state().bad_hash
    }

    /// Most rows this client had staged and uncommitted at once (other devices' rows not counted).
    pub fn max_staged_uncommitted(&self) -> usize {
        self.state().max_ours
    }

    /// Most entries one commit request carried.
    pub fn max_batch_entries(&self) -> usize {
        self.state().max_batch
    }
}
