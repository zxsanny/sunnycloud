#![cfg(windows)]

//! The Windows `PlatformFs` against real NTFS. Links are junctions, which every user may create.

#[path = "support/windows.rs"]
mod support;

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use sunnycloud_daemon::platform_fs::windows::WindowsFs;
use sunnycloud_daemon::platform_fs::{EntryKind, FsError, PlatformFs, TEMP_PREFIX, TempFile};
use support::{Tree, as_share, names_in, tree};
use sync_core::FileSource;

const SWAPS: u32 = 10_000;

fn put(tree: &Tree, name: &str, content: &[u8]) -> Result<(), FsError> {
    let temp = WindowsFs.create_new_in(&tree.dir, name)?;
    temp.write_all_at(0, content).expect("write temp");
    WindowsFs.rename_over_in(&tree.dir, temp, name)
}

#[test]
fn writes_never_leave_the_root_while_the_directory_is_swapped_for_a_junction() {
    // Arrange
    let t = tree();
    fs::create_dir(t.root.join("sub")).expect("sub");
    let done = AtomicBool::new(false);
    let (sub, kept, link) = (t.root.join("sub"), t.root.join("kept"), t.root.join("link"));
    // NTFS refuses to rename a directory while a file in it is open, so a swap waits for its moment.
    let insist = |from: &Path, to: &Path| {
        while fs::rename(from, to).is_err() {
            thread::yield_now();
        }
    };
    let (mut written, mut redirected, mut missing) = (0u32, 0u32, 0u32);

    // Act
    thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..SWAPS {
                insist(&sub, &kept);
                insist(&link, &sub);
                insist(&sub, &link);
                insist(&kept, &sub);
            }
            done.store(true, Ordering::Release);
        });
        let mut i = 0u64;
        while !done.load(Ordering::Acquire) {
            let name = format!("sub/f{}.txt", i % 64);
            i += 1;
            match put(&t, &name, b"payload") {
                Ok(()) => written += 1,
                Err(FsError::EscapesRoot) => redirected += 1,
                Err(e) if e.is_not_found() => missing += 1,
                Err(other) => panic!("write failed with {other:?}"),
            }
        }
    });

    // Assert
    assert_eq!(
        names_in(&t.outside),
        ["secret.txt"],
        "a write left the root"
    );
    assert!(redirected > 0, "no write ever met the junction");
    assert!(written > 0, "no write ever succeeded");
    eprintln!(
        "{written} written, {redirected} refused as EscapesRoot, {missing} between two swaps"
    );
}

#[test]
fn every_operation_through_a_junction_is_refused_and_touches_nothing_outside() {
    // Arrange
    let t = tree();
    let is_escape = |r: Result<(), FsError>| matches!(r, Err(FsError::EscapesRoot));
    let name = "link/secret.txt";

    // Act, Assert
    assert!(is_escape(WindowsFs.open_dir(&t.dir, "link").map(drop)));
    assert!(is_escape(WindowsFs.create_new_in(&t.dir, name).map(drop)));
    assert!(is_escape(WindowsFs.open_for_read(&t.dir, name).map(drop)));
    assert!(is_escape(WindowsFs.stat_no_follow(&t.dir, name).map(drop)));
    assert!(is_escape(WindowsFs.trash(&t.dir, name)));
    assert!(is_escape(WindowsFs.open_for_read(&t.dir, "link").map(drop)));
    assert_eq!(names_in(&t.outside), ["secret.txt"]);
}

#[test]
fn names_ntfs_cannot_hold_are_reported_and_create_nothing() {
    // Arrange
    let t = tree();
    let long = "a".repeat(256);
    let before = names_in(&t.root);

    for name in [
        "CON.txt",
        "nul",
        "COM1",
        "a.",
        "a ",
        "a:stream",
        "real/a:$DATA",
        "a?b",
        r"a\b",
        &long,
    ] {
        // Act
        let created = WindowsFs.create_new_in(&t.dir, name);

        // Assert
        assert!(
            matches!(created, Err(FsError::NameNotRepresentable)),
            "{name:?}: {created:?}"
        );
    }
    for name in ["../x", "real/../../x", "/x"] {
        let created = WindowsFs.create_new_in(&t.dir, name);
        assert!(
            matches!(created, Err(FsError::EscapesRoot)),
            "{name:?}: {created:?}"
        );
    }
    assert_eq!(names_in(&t.root), before);
    assert!(names_in(&t.root.join("real")).is_empty());
}

#[test]
fn a_path_longer_than_260_characters_is_written_listed_and_read() {
    // Arrange
    let t = tree();
    let part = "d".repeat(100);
    let deep = format!("{part}/{part}/{part}");
    fs::create_dir_all(
        t.root
            .canonicalize()
            .expect("verbatim")
            .join(&part)
            .join(&part)
            .join(&part),
    )
    .expect("deep dirs");
    let name = format!("{deep}/file.txt");

    // Act
    put(&t, &name, b"deep").expect("write");
    let read = WindowsFs
        .open_for_read(&t.dir, &name)
        .expect("open")
        .read_at(0, 16)
        .expect("read");

    // Assert
    assert_eq!(&read[..], b"deep");
}

#[test]
fn a_replace_works_while_the_target_is_read_and_the_reader_keeps_the_old_content() {
    // Arrange
    let t = tree();
    put(&t, "real/a.txt", b"old").expect("first write");
    let reader = WindowsFs
        .open_for_read(&t.dir, "real/a.txt")
        .expect("reader");

    // Act
    put(&t, "real/a.txt", b"new!").expect("replace under a reader");

    // Assert
    assert_eq!(&reader.read_at(0, 16).expect("old")[..], b"old");
    assert_eq!(fs::read(t.root.join("real/a.txt")).expect("new"), b"new!");
    assert_eq!(names_in(&t.root.join("real")), ["a.txt"], "no temp left");
}

#[test]
fn a_file_held_by_another_program_is_locked_for_reading_and_for_replacing() {
    // Arrange
    let t = tree();
    let path = t.root.join("real/held.txt");
    fs::write(&path, b"held").expect("seed");
    let holder = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .expect("exclusive lock");

    // Act
    let read = WindowsFs.open_for_read(&t.dir, "real/held.txt");
    let replace = put(&t, "real/held.txt", b"new");
    let stat = WindowsFs.stat_no_follow(&t.dir, "real/held.txt");
    drop(holder);

    // Assert
    assert!(matches!(read, Err(FsError::Locked)), "{read:?}");
    assert!(matches!(replace, Err(FsError::Locked)), "{replace:?}");
    assert_eq!(stat.expect("a lock does not hide the file").size, 4);
    assert_eq!(fs::read(&path).expect("kept"), b"held");
    assert!(WindowsFs.open_for_read(&t.dir, "real/held.txt").is_ok());
}

#[test]
fn a_discarded_temp_is_gone_and_an_absent_file_is_not_found() {
    // Arrange
    let t = tree();
    let temp = WindowsFs.create_new_in(&t.dir, "real/x").expect("temp");
    assert!(temp.name().starts_with(TEMP_PREFIX));

    // Act
    WindowsFs.discard_temp(&t.dir, temp).expect("discard");
    let absent = WindowsFs.open_for_read(&t.dir, "real/x");

    // Assert
    assert!(names_in(&t.root.join("real")).is_empty());
    assert!(absent.expect_err("absent").is_not_found());
}

/// A share knows no POSIX rename or delete.
#[test]
#[ignore = "needs an administrator token: the C$ share"]
fn a_root_on_a_network_share_is_probed_written_replaced_and_listed() {
    // Arrange
    let t = tree();
    let path = as_share(&t.root);
    let root = WindowsFs.open_root(&path).expect("open the root");
    let write = |content: &[u8]| {
        let temp = WindowsFs.create_new_in(&root, "a.txt").expect("temp");
        temp.write_all_at(0, content).expect("write");
        WindowsFs.rename_over_in(&root, temp, "a.txt")
    };

    // Act
    let insensitive = WindowsFs.is_case_insensitive(&root).expect("probe");
    write(b"old").expect("first write");
    write(b"new!").expect("replace");
    let dropped = WindowsFs.create_new_in(&root, "a.txt").expect("temp");
    WindowsFs.discard_temp(&root, dropped).expect("discard");
    let listing = WindowsFs.walk(&root).expect("walk");

    // Assert
    assert!(insensitive);
    assert_eq!(fs::read(path.join("a.txt")).expect("read"), b"new!");
    let files: Vec<_> = listing
        .entries
        .iter()
        .filter(|e| e.stat.kind == EntryKind::File)
        .collect();
    assert_eq!(files.len(), 1, "a temp or the probe was left: {files:?}");
    let stat = WindowsFs.stat_no_follow(&root, "a.txt").expect("stat");
    assert_eq!(files[0].stat, stat);
}

#[test]
fn walk_agrees_with_stat_follows_nothing_and_lists_a_file_locked_against_every_open() {
    // Arrange
    let t = tree();
    fs::write(t.root.join("one.txt"), b"1234567").expect("file");
    fs::hard_link(t.root.join("one.txt"), t.root.join("two.txt")).expect("hard link");
    fs::write(t.root.join("held.txt"), b"held").expect("held");
    for i in 0..1500 {
        File::create(t.root.join(format!("many-{i:04}-with-a-longer-name.txt"))).expect("file");
    }
    let _holder = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(t.root.join("held.txt"))
        .expect("exclusive lock");

    // Act
    let listing = WindowsFs.walk(&t.dir).expect("walk");
    let again = WindowsFs.walk(&t.dir).expect("second walk of one handle");

    // Assert
    let by_name: BTreeMap<_, _> = listing
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.stat))
        .collect();
    assert_eq!(by_name.len(), 1505);
    assert_eq!(listing.entries, again.entries);
    assert_eq!(listing.unrepresentable, 0);
    assert_eq!(by_name["link"].kind, EntryKind::Junction);
    assert_eq!(by_name["real"].kind, EntryKind::Dir);
    assert_eq!(by_name["one.txt"].kind, EntryKind::File);
    assert_eq!(by_name["one.txt"].size, 7);
    assert_eq!(by_name["one.txt"].id, by_name["two.txt"].id);
    for (name, listed) in &by_name {
        let stat = WindowsFs.stat_no_follow(&t.dir, name).expect("stat");
        assert_eq!((listed.kind, listed.id), (stat.kind, stat.id), "{name}");
        if listed.kind == EntryKind::File {
            assert_eq!(
                (listed.size, listed.mtime_ns),
                (stat.size, stat.mtime_ns),
                "{name}"
            );
        }
    }
}

#[test]
fn ids_survive_a_rename_and_the_case_probe_answers_true_and_leaves_nothing() {
    // Arrange
    let t = tree();
    fs::write(t.root.join("a.txt"), b"x").expect("file");
    let file = WindowsFs.file_id(&t.dir, "a.txt").expect("file id");
    let dir = WindowsFs.file_id(&t.dir, "real").expect("dir id");

    // Act
    fs::rename(t.root.join("a.txt"), t.root.join("b.txt")).expect("rename file");
    fs::rename(t.root.join("real"), t.root.join("moved")).expect("rename dir");
    let insensitive = WindowsFs.is_case_insensitive(&t.dir).expect("probe");

    // Assert
    assert_eq!(WindowsFs.file_id(&t.dir, "b.txt").expect("file id"), file);
    assert_eq!(WindowsFs.file_id(&t.dir, "moved").expect("dir id"), dir);
    assert!(insensitive);
    assert_eq!(names_in(&t.root), ["b.txt", "link", "moved"]);
}

#[test]
fn a_file_locked_by_a_program_that_shares_it_reads_as_busy() {
    // Arrange
    let t = tree();
    fs::write(t.root.join("doc"), b"content").expect("file");
    let holder = OpenOptions::new()
        .read(true)
        .write(true)
        .open(t.root.join("doc"))
        .expect("open");
    holder.lock().expect("lock");
    let source = WindowsFs.open_for_read(&t.dir, "doc").expect("shared");

    // Act
    let locked = source.read_at(0, 7);
    holder.unlock().expect("unlock");
    let released = source.read_at(0, 7).expect("read");

    // Assert
    assert_eq!(
        locked.expect_err("locked").kind(),
        std::io::ErrorKind::ResourceBusy
    );
    assert_eq!(released.as_ref(), b"content");
}
