mod front;
mod rules;
mod scanner;
mod settler;
mod watcher;

use std::sync::Arc;

use sync_core_proto::FileHash;
use tempfile::TempDir;
use uuid::Uuid;

use crate::local_index::{Entry, EntryState, LocalIndexStore, NewPair};
use crate::platform_fs::PlatformFs;
use crate::platform_fs::fake::FakeFs;

/// A fake tree and an index with one pair.
struct Fixture {
    _dir: TempDir,
    fs: FakeFs,
    index: Arc<LocalIndexStore>,
    pair_id: i64,
}

fn fixture() -> Fixture {
    fixture_on(false)
}

fn fixture_on(case_insensitive: bool) -> Fixture {
    let dir = TempDir::new().expect("data dir");
    let index = LocalIndexStore::open(dir.path()).expect("index");
    let pair_id = index
        .add_pair(&NewPair {
            server_node_id: Uuid::from_u128(1),
            local_root: "/pair".into(),
            rules: String::new(),
            root_sentinel: "sentinel".into(),
            case_insensitive,
        })
        .expect("pair");
    let fs = FakeFs::new();
    fs.set_case_insensitive(case_insensitive);
    Fixture {
        _dir: dir,
        fs,
        index: Arc::new(index),
        pair_id,
    }
}

impl Fixture {
    /// Puts the path into the index exactly as it is on disk now.
    fn index_path(&self, path: &str, state: EntryState) {
        let root = self.fs.open_root("/pair".as_ref()).expect("root");
        let stat = self.fs.stat_no_follow(&root, path).expect("stat");
        let is_file = stat.kind == crate::platform_fs::EntryKind::File;
        self.index
            .upsert_entries(&[Entry {
                pair_id: self.pair_id,
                rel_path: path.into(),
                node_id: Some(Uuid::new_v4()),
                revision_id: None,
                content_hash: is_file.then(|| FileHash::from([7; 32])),
                size: stat.size,
                mtime_ns: stat.mtime_ns,
                file_id: stat.id,
                state,
                settle_until: None,
                escaped_from: None,
                staged_key: None,
                problem: None,
            }])
            .expect("entry");
    }
}
