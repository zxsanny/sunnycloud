//! What goes wrong with the fake server.

use std::collections::{BTreeMap, HashSet};

use sync_core::SyncError;
use uuid::Uuid;

use super::server::{FakeServer, Node};

/// What a restore brings back.
pub struct Backup {
    nodes: BTreeMap<Uuid, Node>,
    revisions: HashSet<Uuid>,
}

impl FakeServer {
    pub fn set_offline(&self, offline: bool) {
        self.state().offline = offline;
    }

    #[cfg_attr(
        target_os = "macos",
        allow(dead_code, reason = "used by Linux-only tests")
    )]
    /// The client was told that the account is not active.
    pub fn suspend(&self) {
        self.state().suspended = true;
    }

    pub fn panic_times(&self, times: u32) {
        self.state().panics = times;
    }

    /// The next commits happen, but their answers do not arrive.
    pub fn lose_answers(&self, times: u32) {
        self.state().lose_answers = times;
    }

    #[cfg_attr(
        target_os = "macos",
        allow(dead_code, reason = "used by Linux-only tests")
    )]
    /// Fails while offline.
    pub fn answers(&self) -> Result<(), SyncError> {
        self.call().map(drop)
    }

    /// Every upload of a large file and every new folder is refused like this.
    pub fn refuse(&self, error: Option<SyncError>) {
        self.state().refuse = error;
    }

    /// Every file of a batch is refused with this code.
    pub fn refuse_entry(&self, code: Option<&'static str>) {
        self.state().refuse_entry = code;
    }

    /// Runs once while the next file is being committed.
    pub fn during_commit(&self, action: impl FnOnce() + Send + 'static) {
        self.state().during_commit = Some(Box::new(action));
    }

    pub fn backup(&self) -> Backup {
        let state = self.state();
        Backup {
            nodes: state.nodes.clone(),
            revisions: state.revisions.clone(),
        }
    }

    /// The database is restored: what happened since is lost.
    pub fn restore(&self, backup: Backup) {
        let mut state = self.state();
        (state.nodes, state.revisions) = (backup.nodes, backup.revisions);
        state.feed.epoch += 1;
    }

    /// The connection breaks after so many pages of listings.
    pub fn break_listing_after(&self, pages: Option<u32>) {
        self.state().pages_left = pages;
    }

    /// So many files are hashed before the daemon is stopped.
    pub fn stop_hashing_after(&self, files: Option<u32>) {
        self.state().hashes_left = files;
    }
}
