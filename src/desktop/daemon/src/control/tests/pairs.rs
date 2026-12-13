//! Adding, changing and removing pairs, and the decision about a hold (AC-3, AC-4).

use std::os::unix::fs::PermissionsExt;

use sync_core_proto::ChangeState;

use super::*;
use crate::local_index::KeptRow;
use crate::platform_fs::fake::FakeFs;

fn rules(pair_id: PairId, text: &str) -> UpdatePairParams {
    let rules_text = Some(text.to_owned());
    UpdatePairParams {
        pair_id,
        patch: PairPatch { rules_text },
    }
}

impl Daemon<UnixFs> {
    pub(super) fn on_server(&self, node: Uuid) -> Vec<String> {
        self.server.files_below(node).into_keys().collect()
    }

    pub(super) async fn node_of(&self, pair: PairId) -> Uuid {
        let pairs = self.status().await.pairs;
        let found = pairs.iter().find(|view| view.pair_id == pair);
        let node = found.expect("the pair").server_node_id.as_str().to_owned();
        Uuid::parse_str(&node).expect("an id")
    }

    /// A pair whose `count` files are here and on the server.
    async fn synced_pair(&self, count: u32) -> (String, PairId, Uuid) {
        self.start_feed();
        let root = self.folder("root");
        for n in 0..count {
            write(&root, &format!("file {n}"), &format!("content {n}"));
        }
        let pair = self.pair("root").await;
        let node = self.node_of(pair).await;
        let all = count as usize;
        until("every file is on the server", async || {
            self.on_server(node).len() == all && self.is_settled(pair)
        })
        .await;
        // The fake server sees a change at the next poll; a file that is gone by then has no tombstone.
        until("the feed has told of them", async || {
            let cursor = self.index.cursor().expect("index");
            cursor.is_some_and(|cursor| cursor.seq > u64::from(count))
        })
        .await;
        (root, pair, node)
    }

    fn is_settled(&self, pair: PairId) -> bool {
        let state = crate::local_index::EntryState::Dirty;
        let dirty = self.index.entries_in_state(pair.0, state).expect("entries");
        dirty.is_empty()
    }
}

#[tokio::test]
async fn every_fault_of_a_new_pair_has_its_own_error() {
    // Arrange
    let daemon = daemon().await;
    let taken = daemon.server.add_folder(ROOT, "taken");
    let free = daemon.server.add_folder(ROOT, "free");
    let (file, _) = daemon.server.add_file(ROOT, "file", b"content");
    let first = daemon.folder("first");
    let added = daemon.pair_with(&first, at_node(taken)).await;
    added.expect("the first pair");
    let (inside, around) = (daemon.folder("first/inside"), daemon.folder(""));
    let link = daemon.dir.path().join("link");
    std::os::unix::fs::symlink(&first, &link).expect("link");
    let link = link.to_str().expect("UTF-8");
    let (other, read_only) = (daemon.folder("other"), daemon.folder("read only"));
    let mode = std::fs::Permissions::from_mode(0o555);
    std::fs::set_permissions(&read_only, mode).expect("mode");
    let missing = format!("{first}-missing");
    let cases = [
        (inside.as_str(), at_node(free), ControlError::RootNested),
        (&around, at_node(free), ControlError::RootNested),
        (&first, at_node(free), ControlError::RootNested),
        (link, at_node(free), ControlError::RootNested),
        (&read_only, at_node(free), ControlError::RootInvalid),
        (&missing, at_node(free), ControlError::RootInvalid),
        ("other", at_node(free), ControlError::RootInvalid),
        (&other, at_node(taken), ControlError::AlreadyPaired),
        (
            &other,
            at_path("/Taken/", false),
            ControlError::AlreadyPaired,
        ),
        (
            &other,
            at_node(Uuid::from_u128(7)),
            ControlError::UnknownFolder,
        ),
        (&other, at_node(file), ControlError::UnknownFolder),
        (&other, at_path("file/a", true), ControlError::UnknownFolder),
        (
            &other,
            at_path("no/such", false),
            ControlError::UnknownFolder,
        ),
        (&other, at_path("a/../b", true), ControlError::UnknownFolder),
    ];
    daemon.server.calls();

    for (root, target, expected) in cases {
        // Act
        let refused = daemon.pair_with(root, target.clone()).await;

        // Assert
        assert_eq!(refused, Err(expected), "{root} {target:?}");
    }
    assert_eq!(daemon.status().await.pairs.len(), 1);
    assert_eq!(daemon.server.calls(), [""; 0], "nothing is made there");
    let left: Vec<_> = std::fs::read_dir(&other).expect("other").collect();
    assert!(left.is_empty(), "nothing is left here: {left:?}");
}

#[tokio::test]
async fn a_bad_line_of_the_rules_is_named_and_nothing_changes() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    let spec = PairSpec {
        target: at_path("other", true),
        local_root: daemon.folder("other"),
        rules_text: "*.bak\na[\n".to_owned(),
    };

    // Act
    let added = daemon.control.add_pair(spec).await;
    let updated = daemon.control.update_pair(rules(pair, "ok\nok\nb[")).await;

    // Assert
    assert_eq!(added, Err(ControlError::RulesInvalid { line: 2 }));
    assert_eq!(updated, Err(ControlError::RulesInvalid { line: 3 }));
    let pairs = daemon.status().await.pairs;
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].rules_text, "");
}

#[tokio::test]
async fn a_folder_of_another_cloud_is_refused() {
    // Arrange
    let daemon = signed_out(|_| FakeFs::new()).await;
    daemon.sign_in().await;

    // Act
    let refused = daemon
        .pair_with("/home/u/OneDrive", at_path("a", true))
        .await;

    // Assert
    assert_eq!(refused, Err(ControlError::CloudManagedRoot));
}

#[tokio::test]
async fn a_missing_path_is_made_on_the_server_and_the_probe_is_stored() {
    // Arrange
    let daemon = signed_out(|_| FakeFs::new()).await;
    daemon.sign_in().await;
    daemon.fs.set_case_insensitive(true);
    let photos = daemon.server.add_folder(ROOT, "Photos");

    // Act
    let pair = daemon.pair_with("/pair", at_path("photos/2026/May", true));
    let pair = pair.await.expect("the pair");

    // Assert
    assert_eq!(
        daemon.server.calls(),
        ["create_folder 2026", "create_folder May"]
    );
    let stored = daemon.index.get_pair(pair.0).expect("index").expect("pair");
    assert!(stored.case_insensitive);
    let may = daemon.server.node(stored.server_node_id).expect("May");
    assert_eq!(may.name, "May");
    let year = daemon.server.node(may.parent).expect("2026");
    assert_eq!((year.name.as_str(), year.parent), ("2026", photos));
}

#[tokio::test]
async fn an_unknown_pair_is_unknown_to_every_method_and_a_hold_has_to_be_there() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    let (control, nobody) = (&daemon.control, PairId(99));
    let of_nobody = ListEntriesParams {
        pair_id: Some(nobody),
        page: None,
    };
    let decide = |pair_id| ResolveHoldParams {
        pair_id,
        decision: HoldDecision::ConfirmDeletes,
    };

    // Act
    let errors = [
        control.update_pair(rules(nobody, "")).await.err(),
        control.remove_pair(id(nobody)).await.err(),
        control.pause(id(nobody)).await.err(),
        control.resume(id(nobody)).await.err(),
        control.list_skipped(of_nobody.clone()).await.err(),
        control.list_escaped(of_nobody.clone()).await.err(),
        control.list_problems(of_nobody).await.err(),
        control.resolve_hold(decide(nobody)).await.err(),
    ];
    let no_hold = control.resolve_hold(decide(pair)).await;

    // Assert
    assert_eq!(errors, [const { Some(ControlError::UnknownPair) }; 8]);
    assert_eq!(no_hold, Err(ControlError::NoSuchHold));
}

#[tokio::test]
async fn a_new_pair_syncs_and_a_paused_one_waits_for_its_resume() {
    // Arrange
    let daemon = daemon().await;
    let (root, pair, node) = daemon.synced_pair(1).await;

    // Act
    daemon.control.pause(id(pair)).await.expect("paused");
    write(&root, "later", "content");
    daemon.server.add_file(node, "theirs", b"content");
    sleep(Duration::from_millis(300)).await;
    let while_paused = daemon.on_server(node);
    let here_while_paused = Path::new(&root).join("theirs").exists();
    daemon.control.resume(id(pair)).await.expect("resumed");

    // Assert
    assert_eq!(while_paused, ["file 0", "theirs"]);
    assert!(!here_while_paused);
    until("both sides have both files", async || {
        daemon.on_server(node).len() == 3 && Path::new(&root).join("theirs").exists()
    })
    .await;
}

#[tokio::test]
async fn a_pause_ends_a_download_at_once() {
    use crate::pair_worker::tests::poll::Gate;
    // Arrange
    let daemon = daemon().await;
    let (root, pair, node) = daemon.synced_pair(1).await;
    daemon.server.set_gate(Gate::HoldsNext);
    daemon.server.add_file(node, "theirs", b"content");
    until("the download is going", async || {
        daemon.server.holds_a_download()
    })
    .await;

    // Act
    daemon.control.pause(id(pair)).await.expect("paused");
    sleep(Duration::from_millis(50)).await;
    daemon.server.set_gate(Gate::Open);
    sleep(Duration::from_millis(200)).await;
    let while_paused = Path::new(&root).join("theirs").exists();
    daemon.control.resume(id(pair)).await.expect("resumed");

    // Assert
    assert!(!while_paused);
    until("the file is here", async || {
        Path::new(&root).join("theirs").exists()
    })
    .await;
}

#[tokio::test]
async fn new_rules_bring_in_what_the_old_ones_left_out_and_delete_nothing() {
    // Arrange
    let daemon = daemon().await;
    daemon.start_feed();
    let root = daemon.folder("root");
    write(&root, "a.bak", "a");
    write(&root, "b.txt", "b");
    let spec = PairSpec {
        target: at_path("root", true),
        local_root: root.clone(),
        rules_text: "*.bak".to_owned(),
    };
    let pair = daemon.control.add_pair(spec).await.expect("pair");
    let node = daemon.node_of(pair).await;
    daemon.server.add_file(node, "c.bak", b"c");
    until("what is not left out is synced", async || {
        daemon.on_server(node) == ["b.txt", "c.bak"]
    })
    .await;

    // Act
    let updated = daemon.control.update_pair(rules(pair, "*.txt")).await;

    // Assert
    assert_eq!(updated, Ok(()));
    until("the other files are synced", async || {
        daemon.on_server(node) == ["a.bak", "b.txt", "c.bak"]
            && Path::new(&root).join("c.bak").exists()
    })
    .await;
    assert!(Path::new(&root).join("b.txt").exists());
}

#[tokio::test]
async fn a_removed_pair_leaves_every_file_where_it_is() {
    // Arrange
    let daemon = daemon().await;
    let (root, pair, node) = daemon.synced_pair(4).await;

    // Act
    let removed = daemon.control.remove_pair(id(pair)).await;
    write(&root, "later", "content");
    std::fs::remove_file(Path::new(&root).join("file 0")).expect("removed");
    sleep(Duration::from_millis(300)).await;

    // Assert
    assert_eq!(removed, Ok(()));
    assert_eq!(daemon.status().await.pairs, []);
    assert_eq!(daemon.on_server(node).len(), 4);
    assert!(Path::new(&root).join("file 1").exists());
    let again = daemon.pair_with(&root, at_node(node)).await;
    assert!(again.is_ok(), "it can be added again: {again:?}");
}

#[tokio::test]
async fn confirmed_deletes_go_to_the_server_and_refused_ones_come_back() {
    for decision in [
        HoldDecision::ConfirmDeletes,
        HoldDecision::RestoreFromServer,
    ] {
        // Arrange
        let daemon = daemon().await;
        let (root, pair, node) = daemon.synced_pair(5).await;
        for n in 0..4 {
            std::fs::remove_file(Path::new(&root).join(format!("file {n}"))).expect("removed");
        }
        until("the deletes are held", async || {
            daemon.state(pair).await == PairState::HoldMassDelete
        })
        .await;
        let holds = daemon.status().await.holds;
        let held_on_server = daemon.on_server(node).len();

        // Act
        let params = ResolveHoldParams {
            pair_id: pair,
            decision,
        };
        let resolved = daemon.control.resolve_hold(params).await;

        // Assert
        assert_eq!(resolved, Ok(()));
        assert_eq!((holds.len(), holds[0].local_deletes), (1, 4));
        assert_eq!(held_on_server, 5);
        let left = if decision == HoldDecision::ConfirmDeletes {
            1
        } else {
            5
        };
        until("both sides are the same again", async || {
            let here = std::fs::read_dir(&root).expect("root").count() - 1;
            daemon.on_server(node).len() == left && here == left
        })
        .await;
        assert_eq!(daemon.state(pair).await, PairState::Active);
    }
}

#[tokio::test]
async fn a_hold_is_not_resolved_while_its_pair_cannot_act_on_it() {
    // Arrange
    let daemon = daemon().await;
    let (root, pair, _) = daemon.synced_pair(5).await;
    for n in 0..4 {
        std::fs::remove_file(Path::new(&root).join(format!("file {n}"))).expect("removed");
    }
    until("the deletes are held", async || {
        daemon.state(pair).await == PairState::HoldMassDelete
    })
    .await;
    daemon.pairs.stop_all();
    let params = ResolveHoldParams {
        pair_id: pair,
        decision: HoldDecision::ConfirmDeletes,
    };

    // Act
    let offline = daemon.control.resolve_hold(params.clone()).await;
    daemon.control.logout().await.expect("signed out");
    let signed_out = daemon.control.resolve_hold(params).await;

    // Assert
    assert_eq!(offline, Err(ControlError::ServerUnreachable));
    assert_eq!(signed_out, Err(ControlError::NotSignedIn));
    assert_eq!(daemon.state(pair).await, PairState::HoldMassDelete);
}

#[tokio::test]
async fn deletes_of_another_device_go_on_here_after_the_confirmation() {
    // Arrange
    let daemon = daemon().await;
    let (root, pair, _) = daemon.synced_pair(5).await;
    // Paused, so that all of them are looked at together.
    daemon.control.pause(id(pair)).await.expect("paused");
    for entry in daemon.index.entries(pair.0).expect("entries") {
        if entry.rel_path != "file 4" {
            daemon.server.remove(entry.node_id.expect("a node"));
        }
    }
    until("the feed has told of the deletes", async || {
        let rows = daemon.index.kept_rows(pair.0).expect("rows");
        let gone = |row: &&KeptRow| row.item.state != ChangeState::Live;
        rows.iter().filter(gone).count() == 4
    })
    .await;
    daemon.control.resume(id(pair)).await.expect("resumed");
    until("the deletes are held", async || {
        daemon.state(pair).await == PairState::HoldMassDelete
    })
    .await;
    let remote_deletes = daemon.status().await.holds[0].remote_deletes;
    let here = || std::fs::read_dir(&root).expect("root").count() - 1;
    let here_while_held = here();

    // Act
    let params = ResolveHoldParams {
        pair_id: pair,
        decision: HoldDecision::ConfirmDeletes,
    };
    let resolved = daemon.control.resolve_hold(params).await;

    // Assert
    assert_eq!(resolved, Ok(()));
    assert_eq!((remote_deletes, here_while_held), (4, 5));
    until("the files are gone here", async || here() == 1).await;
    assert_eq!(daemon.state(pair).await, PairState::Active);
}

#[tokio::test]
async fn a_pair_that_is_paused_when_it_starts_sends_and_gets_nothing() {
    // Arrange
    let daemon = daemon().await;
    let (root, pair, node) = daemon.synced_pair(1).await;
    daemon.control.pause(id(pair)).await.expect("paused");
    daemon.pairs.stop_all();
    let stored = daemon.index.get_pair(pair.0).expect("index").expect("pair");

    // Act
    let started = daemon.pairs.start(&stored, Arc::clone(&daemon.server));
    write(&root, "later", "content");
    daemon.server.add_file(node, "theirs", b"content");
    sleep(Duration::from_millis(300)).await;

    // Assert
    assert!(started.is_ok(), "{started:?}");
    assert_eq!(daemon.on_server(node), ["file 0", "theirs"]);
    assert!(!Path::new(&root).join("theirs").exists());
}

#[tokio::test]
async fn a_download_of_a_stopped_pair_never_gets_its_name() {
    use crate::pair_worker::tests::poll::Gate;
    // Arrange
    let daemon = daemon().await;
    let (root, _, node) = daemon.synced_pair(1).await;
    daemon.server.set_gate(Gate::HoldsNext);
    daemon.server.add_file(node, "theirs", b"content");
    until("the download is going", async || {
        daemon.server.holds_a_download()
    })
    .await;

    // Act
    daemon.pairs.stop_all();
    daemon.server.set_gate(Gate::Open);
    sleep(Duration::from_millis(200)).await;

    // Assert
    assert!(!Path::new(&root).join("theirs").exists());
}
