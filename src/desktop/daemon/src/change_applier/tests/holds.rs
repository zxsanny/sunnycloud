use ipc_schema::HoldDecision;

use super::*;
use crate::change_applier::Confirmed;
use crate::delete_guard::Resolution;
use crate::local_index::PairState;

const MANY: usize = 200;

/// A device with 200 files in two folders; returns the folder nodes.
fn with_many_files() -> (Device, [Uuid; 2]) {
    let mut a = device();
    let folders = ["a", "b"].map(|path| a.fx.synced_folder(path));
    for i in 0..MANY {
        let folder = ["a", "b"][i % 2];
        a.fx.synced_file(&format!("{folder}/{i}"), format!("content {i}").as_bytes());
    }
    a.is_up_to_date();
    (a, folders)
}

impl Device {
    fn pair_state(&self) -> PairState {
        let pair = self.fx.index.get_pair(self.fx.pair_id).expect("index");
        pair.expect("pair").state
    }

    fn resolve(&self, decision: HoldDecision) -> Resolution {
        let resolved = self.fx.guard.resolve(self.fx.pair_id, decision);
        self.fx.guard.end_hold(self.fx.pair_id).expect("ended");
        resolved.expect("a hold")
    }
}

#[tokio::test]
async fn many_remote_deletes_wait_for_the_user_and_go_when_confirmed() {
    // Arrange
    let (mut a, folders) = with_many_files();
    for node in folders {
        a.fx.server.remove(node);
    }
    a.fx.server.add_file(ROOT, "new", SMALL);

    // Act
    let held = a.pull().await;
    let while_held = a.pull().await;
    let (state, files) = (a.pair_state(), a.paths().len());
    let Resolution::Release(deletes) = a.resolve(HoldDecision::ConfirmDeletes) else {
        panic!("confirmed");
    };
    let confirmed = Arc::new(Confirmed::new(deletes.remote.into_iter().collect()));
    let applied = a.applier.apply(a.run(), Arc::clone(&confirmed)).await;
    let applied = applied.expect("applied");

    // Assert
    assert_eq!(state, PairState::HoldMassDelete);
    assert_eq!(files, MANY + 2, "nothing is applied while the pair is held");
    assert!(held >= 2 && while_held == 0, "{held} {while_held}");
    assert_eq!(applied, Applied::default());
    assert_eq!(a.pair_state(), PairState::Active, "not held again");
    assert!(confirmed.lock().expect("paths").is_empty(), "used once");
    assert_eq!(a.paths(), ["new"]);
    assert_eq!(a.fx.fs.trashed().len(), MANY + 2);
}

#[tokio::test]
async fn local_deletes_taken_back_are_downloaded_again() {
    // Arrange
    let (mut a, folders) = with_many_files();
    let before = a.paths();
    let mut paths = before.clone();
    for path in before.iter().rev() {
        a.fx.fs.remove(path);
    }
    let gone: Vec<&str> = paths.iter().map(String::as_str).collect();
    a.fx.deletes(&gone).await;
    assert_eq!(a.pair_state(), PairState::HoldMassDelete);
    // Meanwhile another device changed one of them.
    let edited = a.node_of("a/0").expect("node");
    a.fx.server.edit(edited, LARGE);

    // Act
    let Resolution::Restore(held) = a.resolve(HoldDecision::RestoreFromServer) else {
        panic!("restored");
    };
    a.applier.restore(held).await.expect("restore");
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    paths.sort();
    assert_eq!(a.paths(), paths);
    assert_eq!(a.node_of("a"), Some(folders[0]));
    assert_eq!(a.fx.fs.read("a/0").expect("file"), LARGE);
    for path in paths.iter().filter(|path| path.contains('/')) {
        a.fx.assert_synced(path);
    }
    a.assert_no_echo().await;
}

#[tokio::test]
async fn remote_deletes_taken_back_stay_here_and_are_new_for_the_server() {
    // Arrange
    let (mut a, folders) = with_many_files();
    for node in folders {
        a.fx.server.remove(node);
    }
    a.pull().await;

    // Act
    let Resolution::Restore(held) = a.resolve(HoldDecision::RestoreFromServer) else {
        panic!("restored");
    };
    a.applier.restore(held).await.expect("restore");
    let applied = a.apply().await;
    let paths = a.paths();
    let all: Vec<&str> = paths.iter().map(String::as_str).collect();
    a.fx.changes(&all).await;

    // Assert
    assert_eq!(applied, Applied::default());
    assert_eq!(paths.len(), MANY + 2);
    assert!(a.fx.fs.trashed().is_empty());
    assert_eq!(a.fx.server.names().len(), MANY + 2);
    a.fx.assert_synced("a/0");
}
