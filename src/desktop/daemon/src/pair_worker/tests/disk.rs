//! Renames on the real disk: what ids, listings and other spellings of a name do is the file system's business.

use std::collections::BTreeSet;
use std::fs;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;

use sc_clock::SystemClock;
use tempfile::TempDir;

use super::server::{FakeServer, ROOT};
use super::{SMALL, set, setup};
use crate::delete_guard::{DeleteGuard, create_sentinel};
use crate::local_index::{LocalIndexStore, NewPair};
use crate::pair_worker::changes::{Context, Pass};
use crate::platform_fs::PlatformFs;
#[cfg(target_os = "linux")]
use crate::platform_fs::linux::LinuxFs as DiskFs;
#[cfg(windows)]
use crate::platform_fs::windows::WindowsFs as DiskFs;

struct Disk {
    _data: TempDir,
    root: TempDir,
    ctx: Arc<Context<DiskFs, FakeServer>>,
    case_insensitive: bool,
}

fn disk() -> Disk {
    let data = TempDir::new().expect("data dir");
    let root = TempDir::new().expect("root");
    let index = Arc::new(LocalIndexStore::open(data.path()).expect("index"));
    let disk = DiskFs::new();
    let dir = disk.open_root(root.path()).expect("open");
    let case_insensitive = disk.is_case_insensitive(&dir).expect("probe");
    let pair = NewPair {
        server_node_id: ROOT,
        local_root: root.path().to_str().expect("utf-8").to_owned(),
        rules: String::new(),
        root_sentinel: create_sentinel(&disk, &dir).expect("sentinel"),
        case_insensitive,
    };
    let pair_id = index.add_pair(&pair).expect("pair");
    index.finish_merge(pair_id, &[]).expect("merged");
    let threshold = NonZeroU32::new(200).expect("not zero");
    let ctx = Context {
        fs: Arc::new(disk),
        server: Arc::default(),
        index: Arc::clone(&index),
        guard: Arc::new(DeleteGuard::new(index, threshold)),
        link: Arc::default(),
        clock: Arc::new(SystemClock::new()),
        setup: setup(pair_id),
    };
    Disk {
        _data: data,
        root,
        ctx: Arc::new(ctx),
        case_insensitive,
    }
}

impl Disk {
    fn path(&self, path: &str) -> PathBuf {
        self.root.path().join(path)
    }

    /// Sends the changes and the deletes, and returns the calls they took.
    async fn sync(&self, paths: &[&str]) -> Vec<String> {
        let mut pass = Pass::open(Arc::clone(&self.ctx))
            .expect("open")
            .expect("active");
        let report = pass.send_changes(&set(paths), &BTreeSet::new()).await;
        let gone = report.expect("changes").gone;
        pass.send_deletes(&gone, false).await.expect("deletes");
        self.ctx.server.calls()
    }

    fn paths(&self) -> Vec<String> {
        let entries = self.ctx.index.entries(self.ctx.setup.pair_id);
        let mut paths: Vec<_> = entries
            .expect("entries")
            .into_iter()
            .map(|e| e.rel_path)
            .collect();
        paths.sort();
        paths
    }
}

#[tokio::test]
async fn renamed_folders_and_files_are_moves() {
    // Arrange
    let disk = disk();
    fs::create_dir_all(disk.path("d/sub")).expect("folders");
    fs::write(disk.path("d/sub/x"), SMALL).expect("file");
    fs::write(disk.path("Report.txt"), SMALL).expect("file");
    disk.sync(&["d", "d/sub/x", "Report.txt"]).await;

    // Act
    fs::rename(disk.path("d"), disk.path("e")).expect("rename");
    fs::rename(disk.path("Report.txt"), disk.path("report.txt")).expect("rename");
    let all = ["d", "d/sub/x", "e", "e/sub/x", "Report.txt", "report.txt"];
    let renamed = disk.sync(&all).await;
    fs::rename(disk.path("e/sub"), disk.path("e/SUB")).expect("rename");
    let inside = disk.sync(&["e/sub", "e/sub/x", "e/SUB", "e/SUB/x"]).await;

    // Assert
    let mut sorted = renamed;
    sorted.sort();
    assert_eq!(sorted, ["move e", "move report.txt"]);
    assert_eq!(inside, ["move SUB"], "{}", disk.case_insensitive);
    assert_eq!(disk.paths(), ["e", "e/SUB", "e/SUB/x", "report.txt"]);
}
