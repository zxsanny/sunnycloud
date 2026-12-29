//! A download that is wrong, and a daemon that is stopped in the middle, leave the old file or the new one.

use std::sync::Mutex;
use std::time::Duration;

use sc_error::TransportKind;
use sync_core::SyncError;

use super::*;
use crate::change_applier::pass::aside;
use crate::change_applier::start;
use crate::platform_fs::{PlatformFs, TEMP_PREFIX, TempFile};

impl Device {
    fn temps(&self) -> Vec<String> {
        let mut paths = self.fx.fs.paths();
        paths.retain(|path| path.contains(TEMP_PREFIX));
        paths
    }
}

#[tokio::test]
async fn content_that_does_not_match_never_gets_the_name() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("f", SMALL);
    let before = a.fx.entry("f");
    a.is_up_to_date();
    a.fx.server.edit(node, LARGE);
    a.fx.server.add_file(ROOT, "new", LARGE);
    let wrong = SyncError::HashMismatch { block: 0 };
    a.fx.server.refuse_download(Some(wrong));

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 2);
    assert_eq!(a.fx.fs.read("f").expect("file"), SMALL);
    assert_eq!(a.fx.entry("f"), before);
    assert_eq!(a.paths(), ["f"]);
}

#[tokio::test]
async fn content_that_is_not_on_the_disk_never_gets_the_name() {
    // Arrange
    let mut a = device();
    a.fx.server.add_file(ROOT, "new", LARGE);
    let fs = a.fx.fs.clone();
    a.fx.server.during_download(move || fs.set_read_only());

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 1);
    assert!(a.fx.entry("new").is_none());
    assert!(a.paths().is_empty(), "{:?}", a.paths());
}

#[tokio::test]
async fn one_file_that_cannot_be_downloaded_does_not_stop_the_others() {
    // Arrange
    let mut a = device();
    for i in 0..50 {
        a.fx.server.add_file(ROOT, &format!("f{i}"), SMALL);
    }
    a.fx.server.add_file(ROOT, "lost", LARGE);
    a.fx.server.lose_content(LARGE);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 1);
    assert_eq!(a.paths().len(), 50);
    assert!(a.fx.entry("lost").is_none());
    a.fx.assert_synced("f0");
}

#[tokio::test]
async fn a_stop_before_the_rename_leaves_the_old_file_and_is_made_up_for() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("f", SMALL);
    let before = a.fx.entry("f");
    a.is_up_to_date();
    for path in ["f", "new"] {
        match path {
            "f" => a.fx.server.edit(node, LARGE),
            _ => drop(a.fx.server.add_file(ROOT, "new", LARGE)),
        }
        a.fx.fs.before_rename(Some(Arc::new(move |target| {
            assert_ne!(target, path, "stopped here");
        })));

        // Act
        a.poll();
        let stopped = a.try_apply().await;
        let left = a.temps();
        a.fx.fs.before_rename(None);
        a.restart().await;

        // Assert
        assert!(matches!(stopped, Err(Stop::Panicked(_))), "{stopped:?}");
        assert!(!left.is_empty());
        assert!(a.temps().is_empty());
        if path == "f" {
            assert_eq!(a.fx.fs.read("f").expect("file"), SMALL);
            assert_eq!(a.fx.entry("f"), before);
        } else {
            assert!(a.fx.entry("new").is_none(), "or it would count as deleted");
        }
    }

    // Act
    let left = a.pull().await;

    // Assert
    assert_eq!(left, 0);
    a.fx.assert_synced("f");
    a.fx.assert_synced("new");
}

#[tokio::test]
async fn a_stop_after_the_rename_is_noticed() {
    // Arrange: the index as it is before the row is finished.
    let mut a = device();
    let node = a.fx.synced_file("f", SMALL);
    a.is_up_to_date();
    a.fx.server.edit(node, LARGE);
    a.poll();
    let entry = a.fx.entry("f").expect("entry");
    a.fx.index.begin_write(&entry, node).expect("begin");

    // Act
    a.restart().await;

    // Assert
    assert_eq!(a.fx.entry("f"), Some(entry));
    let unfinished = a.fx.index.unfinished_writes(a.fx.pair_id);
    assert!(unfinished.expect("writes").is_empty());
    assert_eq!(a.apply().await.waiting, 0, "the row is still applied");
    a.fx.assert_synced("f");
}

#[tokio::test]
async fn a_start_waits_for_a_download_that_gets_its_name_at_that_moment() {
    // Arrange: the pair starts again while a run from before is between the entry and the name of a file.
    let mut a = device();
    a.fx.server.add_file(ROOT, "new", LARGE);
    a.poll();
    let setup = Arc::clone(&a.applier.setup);
    let started = Arc::new(Mutex::new(None));
    let starting = Arc::clone(&started);
    a.fx.fs.before_rename(Some(Arc::new(move |_| {
        let setup = Arc::clone(&setup);
        let start = std::thread::spawn(move || start::recover(&setup).expect("recover"));
        std::thread::sleep(Duration::from_millis(200));
        *starting.lock().expect("start") = Some(start);
    })));

    // Act
    let waiting = a.apply().await.waiting;
    let start = started.lock().expect("start").take().expect("a rename");
    let is_ready = start.join().expect("no panic");

    // Assert
    assert!(is_ready);
    assert_eq!(waiting, 0);
    a.fx.assert_synced("new");
}

#[tokio::test]
async fn without_the_root_nothing_is_decided_about_an_unfinished_download() {
    // Arrange: the entry of a new file is there, the file is not.
    let mut a = device();
    a.fx.server.add_file(ROOT, "new", LARGE);
    a.poll();
    a.fx.fs
        .before_rename(Some(Arc::new(|_| panic!("stopped here"))));
    a.try_apply().await.expect_err("stopped");
    a.fx.fs.before_rename(None);
    a.fx.fs.rename(SENTINEL_NAME, "elsewhere");

    // Act
    let is_ready = a.applier.recover().await.expect("recover");
    let applied = a.apply().await;
    a.fx.fs.rename("elsewhere", SENTINEL_NAME);
    let left = a.apply().await.waiting;

    // Assert
    assert!(!is_ready);
    assert_eq!(applied, Applied::default());
    assert_eq!(left, 0);
    a.fx.assert_synced("new");
}

#[tokio::test]
async fn a_file_that_cannot_be_replaced_now_keeps_its_entry() {
    // Arrange
    let mut a = device();
    let node = a.fx.synced_file("f", SMALL);
    let before = a.fx.entry("f");
    a.is_up_to_date();
    a.fx.server.edit(node, LARGE);
    a.fx.fs.lock_file("f");

    // Act
    let waiting = a.pull().await;
    let kept = a.fx.entry("f");
    let temps = a.temps();
    a.fx.fs.unlock_file("f");
    let left = a.apply().await.waiting;

    // Assert
    assert_eq!((waiting, left), (1, 0));
    assert_eq!(kept, before);
    assert!(temps.is_empty(), "{temps:?}");
    a.fx.assert_synced("f");
}

#[tokio::test]
async fn at_the_start_old_temp_files_go_unless_they_are_the_only_copy() {
    // Arrange
    let mut a = device();
    a.fx.synced_folder("d");
    let waits = a.fx.synced_file("d/waits", SMALL);
    a.fx.synced_file("d/trashing", LARGE);
    let root = a.fx.fs.open_root("/pair".as_ref()).expect("root");
    let stale = a.fx.fs.create_new_in(&root, "d/x").expect("temp");
    stale.write_all_at(0, b"half").expect("write");
    // The trash of Windows was stopped with the file under its second name.
    let second_name = format!("d/{TEMP_PREFIX}second");
    a.fx.fs.rename("d/trashing", &second_name);
    // Two files were exchanging their names.
    let aside = aside("d", waits);
    let mut entry = a.fx.entry("d/waits").expect("entry");
    entry.rel_path = aside.clone();
    a.fx.fs.rename("d/waits", &aside);
    a.fx.index.move_entry("d/waits", &entry).expect("move");

    // Act
    a.restart().await;

    // Assert
    assert_eq!(a.temps(), [aside]);
    assert_eq!(a.fx.fs.read("d/trashing").expect("file"), LARGE);
    a.fx.assert_synced("d/trashing");
}

#[tokio::test]
async fn when_the_server_is_gone_the_rest_waits_for_it() {
    // Arrange
    let mut a = device();
    for i in 0..100 {
        a.fx.server.add_file(ROOT, &format!("f{i}"), LARGE);
    }
    a.poll();
    let gone = SyncError::Transport(TransportKind::Connect);
    a.fx.server.refuse_download(Some(gone));

    // Act
    let stopped = a.try_apply().await;
    let tries = a.fx.server.calls().len();
    let temps = a.temps();
    a.fx.server.refuse_download(None);
    let left = a.apply().await.waiting;

    // Assert
    assert!(matches!(stopped, Err(Stop::Server(_))), "{stopped:?}");
    assert!(tries < 100, "{tries}");
    assert!(temps.is_empty(), "{temps:?}");
    assert_eq!(left, 0);
    assert_eq!(a.paths().len(), 100);
}
