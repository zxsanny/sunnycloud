mod decide;
mod deletes;
mod disk;
mod faults;
pub(crate) mod feed;
mod moves;
pub(crate) mod poll;
pub(crate) mod server;
mod uploads;
mod worker;

use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use sc_clock::SystemClock;
use tempfile::TempDir;
use uuid::Uuid;

use super::PairLink;
use super::changes::{Context, Pass, Report};
use super::outcome::Stop;
use super::worker::WorkerSetup;
use crate::delete_guard::{DeleteGuard, create_sentinel};
use crate::local_index::{Entry, EntryState, LocalIndexStore, NewPair, PairCheckpoints};
use crate::platform_fs::PlatformFs;
use crate::platform_fs::fake::FakeFs;
use server::{FakeServer, ROOT, hash_of};

const SMALL_FILE_MAX: u64 = 16;
pub(crate) const SMALL: &[u8] = b"small";
pub(crate) const LARGE: &[u8] = b"a file above the small file limit";

pub(crate) struct Fixture {
    _dir: Arc<TempDir>,
    pub fs: FakeFs,
    pub server: Arc<FakeServer>,
    pub index: Arc<LocalIndexStore>,
    pub guard: Arc<DeleteGuard>,
    pub link: Arc<PairLink>,
    pub pair_id: i64,
    /// The server folder of the pair.
    pub top: Uuid,
}

pub(crate) fn fixture() -> Fixture {
    fixture_on(false)
}

pub(crate) fn fixture_on(case_insensitive: bool) -> Fixture {
    let dir = TempDir::new().expect("data dir");
    let index = Arc::new(LocalIndexStore::open(dir.path()).expect("index"));
    let guard = Arc::new(DeleteGuard::new(
        Arc::clone(&index),
        NonZeroU32::new(200).expect("not zero"),
    ));
    let (fs, pair_id) = add_pair(&index, case_insensitive, ROOT);
    Fixture {
        _dir: Arc::new(dir),
        fs,
        server: Arc::default(),
        index,
        guard,
        link: Arc::default(),
        pair_id,
        top: ROOT,
    }
}

/// Another pair of the same computer, with a server folder of its own.
pub(crate) fn another_pair(first: &Fixture, top: Uuid) -> Fixture {
    let (fs, pair_id) = add_pair(&first.index, false, top);
    Fixture {
        _dir: Arc::clone(&first._dir),
        fs,
        server: Arc::clone(&first.server),
        index: Arc::clone(&first.index),
        guard: Arc::clone(&first.guard),
        link: Arc::default(),
        pair_id,
        top,
    }
}

/// A pair with its own fake tree. One unrelated synced file keeps the root from looking emptied.
fn add_pair(index: &LocalIndexStore, case_insensitive: bool, top: Uuid) -> (FakeFs, i64) {
    let fs = FakeFs::new();
    fs.set_case_insensitive(case_insensitive);
    let root = fs.open_root("/pair".as_ref()).expect("root");
    let pair_id = index
        .add_pair(&NewPair {
            server_node_id: top,
            local_root: "/pair".into(),
            rules: String::new(),
            root_sentinel: create_sentinel(&fs, &root).expect("sentinel"),
            case_insensitive,
        })
        .expect("pair");
    index.finish_merge(pair_id, &[]).expect("merged");
    fs.add_file("unrelated", b"");
    (fs, pair_id)
}

fn setup(pair_id: i64) -> WorkerSetup {
    WorkerSetup {
        pair_id,
        small_file_max: SMALL_FILE_MAX,
        sparse_warn_bytes: u64::MAX,
        gather: Duration::from_millis(1),
        delete_quiet: Duration::from_millis(20),
        retry_base: Duration::from_millis(5),
        retry_max: Duration::from_millis(20),
        lock_retry_initial: Duration::from_millis(50),
        lock_retry_max: Duration::from_millis(200),
    }
}

impl Fixture {
    fn context(&self) -> Arc<Context<FakeFs, FakeServer>> {
        Arc::new(Context {
            fs: Arc::new(self.fs.clone()),
            server: Arc::clone(&self.server),
            index: Arc::clone(&self.index),
            guard: Arc::clone(&self.guard),
            link: Arc::clone(&self.link),
            clock: Arc::new(SystemClock::new()),
            setup: setup(self.pair_id),
        })
    }

    fn pass(&self) -> Pass<FakeFs, FakeServer> {
        Pass::open(self.context())
            .expect("open")
            .expect("the pair sends changes")
    }

    /// Whether the worker sends anything now.
    pub fn sends(&self) -> bool {
        let pass = Pass::open(self.context());
        pass.expect("open").is_some()
    }

    pub async fn try_changes(&self, paths: &[&str]) -> Result<Report, Stop> {
        self.pass()
            .send_changes(&set(paths), &BTreeSet::new())
            .await
    }

    /// Hands over settled paths; returns the paths that are gone.
    pub async fn changes(&self, paths: &[&str]) -> BTreeSet<String> {
        let report = self.try_changes(paths).await.expect("changes");
        assert!(report.again.is_empty(), "{:?}", report.again);
        report.gone
    }

    pub async fn deletes(&self, paths: &[&str]) {
        self.pass()
            .send_deletes(&set(paths), false)
            .await
            .expect("deletes");
    }

    pub fn entry(&self, path: &str) -> Option<Entry> {
        self.index.get_entry(self.pair_id, path).expect("entry")
    }

    /// A file that is the same here and on the server, as a download leaves it. Returns its node.
    pub fn synced_file(&self, path: &str, data: &[u8]) -> Uuid {
        self.fs.add_file(path, data);
        let (parent_path, name) = super::changes::split(path);
        let parent = match parent_path {
            "" => self.top,
            folder => self.entry(folder).and_then(|e| e.node_id).expect("parent"),
        };
        let (node, revision) = self.server.add_file(parent, name, data);
        let pass = self.pass();
        let super::changes::Seen::There(stat) = pass.look(path) else {
            panic!("the file is there")
        };
        pass.store(&Entry {
            node_id: Some(node),
            revision_id: Some(revision),
            content_hash: Some(hash_of(data).file_hash),
            state: EntryState::Synced,
            ..pass.new_entry(path, &stat)
        })
        .expect("store");
        node
    }

    pub fn synced_folder(&self, path: &str) -> Uuid {
        self.fs.add_dir(path);
        let (parent_path, name) = super::changes::split(path);
        let parent = match parent_path {
            "" => self.top,
            folder => self.entry(folder).and_then(|e| e.node_id).expect("parent"),
        };
        let node = self.server.add_folder(parent, name);
        let pass = self.pass();
        let super::changes::Seen::There(stat) = pass.look(path) else {
            panic!("the folder is there")
        };
        pass.store(&Entry {
            node_id: Some(node),
            state: EntryState::Synced,
            ..pass.new_entry(path, &stat)
        })
        .expect("store");
        node
    }

    fn checkpoints(&self) -> PairCheckpoints {
        PairCheckpoints::new(Arc::clone(&self.index), self.pair_id)
    }

    /// Index, disk and server agree about the file.
    pub fn assert_synced(&self, path: &str) {
        let entry = self.entry(path).expect("entry");
        assert_eq!(entry.state, EntryState::Synced);
        assert_eq!(entry.problem, None);
        assert_eq!(entry.staged_key, None);
        let hash = hash_of(&self.fs.read(path).expect("file")).file_hash;
        assert_eq!(entry.content_hash, Some(hash));
        let node = self.server.node(entry.node_id.expect("node"));
        let file = node.expect("server node").file;
        assert_eq!(file, Some((entry.revision_id.expect("revision"), hash)));
    }
}

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}
