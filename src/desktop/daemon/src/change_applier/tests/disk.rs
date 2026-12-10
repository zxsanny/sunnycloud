//! The same on the real disk: names, ids, times and replacing are the file system's business.

use std::fs;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

use super::*;
use crate::delete_guard::create_sentinel;
use crate::local_index::NewPair;
use crate::platform_fs::PlatformFs;
#[cfg(target_os = "linux")]
use crate::platform_fs::linux::LinuxFs as DiskFs;
#[cfg(windows)]
use crate::platform_fs::windows::WindowsFs as DiskFs;

#[tokio::test]
async fn files_come_change_move_and_exchange_names() {
    // Arrange
    let a = device();
    let (server, index) = (Arc::clone(&a.fx.server), Arc::clone(&a.fx.index));
    let root = TempDir::new().expect("root");
    let disk = DiskFs::new();
    let dir = disk.open_root(root.path()).expect("open");
    let pair = NewPair {
        server_node_id: ROOT,
        local_root: root.path().to_str().expect("utf-8").to_owned(),
        rules: String::new(),
        root_sentinel: create_sentinel(&disk, &dir).expect("sentinel"),
        case_insensitive: disk.is_case_insensitive(&dir).expect("probe"),
    };
    let pair_id = index.add_pair(&pair).expect("pair");
    let applier = ChangeApplier::new(ApplierSetup {
        fs: Arc::new(disk),
        server: Arc::clone(&server),
        index: Arc::clone(&index),
        guard: Arc::clone(&a.fx.guard),
        link: Arc::default(),
        pair_id,
    });
    let mut seen = SeenNodes::new();
    let mut pull = async || {
        let items = server.changes(&mut seen);
        index.take_rows(&items, Cursor::new(1, 1)).expect("rows");
        applier.apply(BTreeSet::new()).await.expect("applied")
    };
    a.fx.fs.add_file("f", b"");
    let written = Duration::new(1_600_000_000, 123_456_000);
    let mtime_ns = i64::try_from(written.as_nanos()).expect("in range");
    a.fx.fs.edit_file("f", SMALL, mtime_ns);
    a.fx.changes(&["f"]).await;
    let f = a.node_of("f").expect("node");
    let d = server.add_folder(ROOT, "d");
    let (g, _) = server.add_file(d, "g", LARGE);

    // Act
    let new = pull().await;
    let time = fs::metadata(root.path().join("f"))
        .and_then(|meta| meta.modified())
        .expect("time");
    server.edit(g, b"changed");
    server.relocate(d, ROOT, "D");
    server.relocate(f, d, "g");
    server.relocate(g, ROOT, "f");
    let changed = pull().await;
    let again = pull().await;

    // Assert
    assert_eq!([new, changed, again], [Applied::default(); 3]);
    assert_eq!(time, SystemTime::UNIX_EPOCH + written);
    let read = |path: &str| fs::read(root.path().join(path)).expect("file");
    assert_eq!(read("f"), b"changed");
    assert_eq!(read("D/g"), SMALL);
    let mut names: Vec<_> = fs::read_dir(root.path())
        .expect("root")
        .map(|e| e.expect("entry").file_name().into_string().expect("name"))
        .collect();
    names.sort();
    assert_eq!(names, [SENTINEL_NAME, "D", "f"]);
}
