//! The same on the real disk: names, ids, times and replacing are the file system's business.

use std::fs;
use std::path::Path;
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

/// Applies the changes of the server of `a` to the folder `root` of the real disk.
fn on_disk(a: &Device, root: &Path) -> ChangeApplier<DiskFs, FakeServer> {
    let disk = DiskFs::new();
    let dir = disk.open_root(root).expect("open");
    let pair = NewPair {
        server_node_id: ROOT,
        local_root: root.to_str().expect("utf-8").to_owned(),
        rules: String::new(),
        root_sentinel: create_sentinel(&disk, &dir).expect("sentinel"),
        case_insensitive: disk.is_case_insensitive(&dir).expect("probe"),
    };
    let pair_id = a.fx.index.add_pair(&pair).expect("pair");
    a.fx.index.finish_merge(pair_id, &[]).expect("merged");
    ChangeApplier::new(Arc::new(ApplierSetup {
        fs: Arc::new(disk),
        server: Arc::clone(&a.fx.server),
        index: Arc::clone(&a.fx.index),
        guard: Arc::clone(&a.fx.guard),
        link: Arc::default(),
        pair_id,
    }))
}

#[tokio::test]
async fn files_come_change_move_and_exchange_names() {
    // Arrange
    let a = device();
    let (server, index) = (Arc::clone(&a.fx.server), Arc::clone(&a.fx.index));
    let root = TempDir::new().expect("root");
    let applier = on_disk(&a, root.path());
    let mut seen = SeenNodes::new();
    let mut pull = async || {
        let items = server.changes(&mut seen);
        index.take_rows(&items, Cursor::new(1, 1)).expect("rows");
        applier
            .apply(a.run(), BTreeSet::new())
            .await
            .expect("applied")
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

/// The names of the hostile corpus (DS-12) that the server accepts, and how Windows saves them.
const ACCEPTED: [(&str, &str); 17] = [
    ("..\\x", "..%5Cx"),
    ("a\\..\\..\\x", "a%5C..%5C..%5Cx"),
    ("C:\\x", "C%3A%5Cx"),
    ("\\\\host\\s\\x", "%5C%5Chost%5Cs%5Cx"),
    ("CON", "CON%5F"),
    ("NUL.txt", "NUL%5F.txt"),
    ("COM1", "COM1%5F"),
    ("lpt1.log", "lpt1%5F.log"),
    ("file.", "file%2E"),
    ("file ", "file%20"),
    ("a|b?*\"", "a%7Cb%3F%2A%22"),
    ("f.txt:hidden", "f.txt%3Ahidden"),
    ("f.txt::$DATA", "f.txt%3A%3A$DATA"),
    ("f.txt:s:$DATA", "f.txt%3As%3A$DATA"),
    ("a\u{200B}b", "a\u{200B}b"),
    ("a:b", "a%3Ab (2)"),
    ("a%3Ab", "a%3Ab"),
];

#[tokio::test]
async fn hostile_names_touch_nothing_but_their_own_file() {
    // Arrange
    let (outer, a) = (TempDir::new().expect("outer"), device());
    let root = outer.path().join("root");
    fs::create_dir(&root).expect("root");
    let applier = on_disk(&a, &root);
    let (server, index) = (&a.fx.server, &a.fx.index);
    for canary in [outer.path().join("x"), root.join("f.txt")] {
        fs::write(canary, b"canary").expect("canary");
    }
    for name in ["..", "../x", "/etc/x", "a/../../x", "a\nb", "a\u{2066}b"] {
        server.add_file(ROOT, name, SMALL);
    }
    let long = "n".repeat(255);
    for (name, _) in ACCEPTED.iter().copied().chain([(long.as_str(), "")]) {
        server.add_file(ROOT, name, name.as_bytes());
    }
    let mut seen = SeenNodes::new();

    // Act: again for what waited, because the real name was given to the escaped one at first
    let mut waiting = 1;
    for _ in 0..3 {
        let items = server.changes(&mut seen);
        index.take_rows(&items, Cursor::new(1, 1)).expect("rows");
        waiting = applier
            .apply(a.run(), BTreeSet::new())
            .await
            .expect("applied")
            .waiting;
    }

    // Assert
    assert_eq!(waiting, 0);
    let names = |dir: &Path| {
        let entries = fs::read_dir(dir).expect("listing");
        let names = entries.map(|e| e.expect("entry").file_name().into_string().expect("name"));
        names.collect::<BTreeSet<_>>()
    };
    assert_eq!(names(outer.path()), ["root", "x"].map(str::to_owned).into());
    let saved = |(name, escaped): &(&str, &str)| {
        let saved = if cfg!(windows) { escaped } else { name };
        ((*saved).to_owned(), (*name).to_owned())
    };
    let saved: Vec<_> = ACCEPTED.iter().map(saved).collect();
    let mut expected: BTreeSet<_> = saved.iter().map(|(saved, _)| saved.clone()).collect();
    expected.extend([SENTINEL_NAME.to_owned(), "f.txt".to_owned(), long]);
    assert_eq!(names(&root), expected);
    for (saved, name) in &saved {
        assert_eq!(fs::read(root.join(saved)).expect(saved), name.as_bytes());
    }
    for canary in [outer.path().join("x"), root.join("f.txt")] {
        assert_eq!(fs::read(canary).expect("canary"), b"canary");
    }
}
