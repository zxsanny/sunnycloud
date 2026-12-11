mod deletes;
mod disk;
mod holds;
mod local_changes;
mod names;
mod rows;
mod stops;

use std::collections::BTreeSet;
use std::sync::Arc;

use sync_core_proto::Cursor;
use uuid::Uuid;

use super::{Applied, ApplierSetup, ChangeApplier};
use crate::delete_guard::SENTINEL_NAME;
use crate::local_index::EntryState;
use crate::pair_worker::tests::feed::SeenNodes;
use crate::pair_worker::tests::server::{FakeServer, ROOT};
use crate::pair_worker::tests::{Fixture, LARGE, SMALL, fixture, fixture_on};
use crate::pair_worker::{Run, Stop};
use crate::platform_fs::fake::FakeFs;

/// One computer: its disk, its index, its pair worker and what it read of the feed.
pub(crate) struct Device {
    pub fx: Fixture,
    pub applier: ChangeApplier<FakeFs, FakeServer>,
    seen: SeenNodes,
}

pub(crate) fn device() -> Device {
    with(fixture())
}

/// Another computer of the same account.
pub(crate) fn second_device(first: &Device) -> Device {
    let mut fx = fixture();
    fx.server = Arc::clone(&first.fx.server);
    with(fx)
}

pub(crate) fn with(fx: Fixture) -> Device {
    Device {
        applier: applier(&fx),
        fx,
        seen: SeenNodes::new(),
    }
}

fn applier(fx: &Fixture) -> ChangeApplier<FakeFs, FakeServer> {
    ChangeApplier::new(applier_setup(fx))
}

pub(crate) fn applier_setup(fx: &Fixture) -> Arc<ApplierSetup<FakeFs, FakeServer>> {
    Arc::new(ApplierSetup {
        fs: Arc::new(fx.fs.clone()),
        server: Arc::clone(&fx.server),
        index: Arc::clone(&fx.index),
        guard: Arc::clone(&fx.guard),
        link: Arc::clone(&fx.link),
        pair_id: fx.pair_id,
    })
}

impl Device {
    /// What the feed says until now is nothing new.
    pub fn is_up_to_date(&mut self) {
        self.fx.server.changes(&mut self.seen);
        self.fx.server.calls();
    }

    pub fn poll(&mut self) {
        self.fx.link.poll_starts();
        let items = self.fx.server.changes(&mut self.seen);
        let last = items.iter().map(|item| item.seq).max().unwrap_or(0);
        self.fx
            .index
            .take_rows(&items, Cursor::new(1, last))
            .expect("rows");
    }

    pub fn run(&self) -> Run {
        self.fx.link.start_run().expect("no other run")
    }

    pub async fn try_apply(&self) -> Result<Applied, Stop> {
        self.applier.apply(self.run(), BTreeSet::new()).await
    }

    pub async fn apply(&self) -> Applied {
        self.try_apply().await.expect("applied")
    }

    /// Reads the feed and applies it; returns how many rows wait.
    pub async fn pull(&mut self) -> usize {
        self.poll();
        self.apply().await.waiting
    }

    /// The daemon stops and starts again.
    pub async fn restart(&mut self) {
        self.applier = applier(&self.fx);
        let is_ready = self.applier.recover().await.expect("recover");
        assert!(is_ready, "the root is there");
    }

    /// The files and folders of the user.
    pub fn paths(&self) -> Vec<String> {
        let mut paths = self.fx.fs.paths();
        paths.retain(|path| path != SENTINEL_NAME && path != "unrelated");
        paths
    }

    pub fn node_of(&self, path: &str) -> Option<Uuid> {
        self.fx.entry(path)?.node_id
    }

    /// The hints for everything on this disk send nothing: the server has it all.
    pub async fn assert_no_echo(&self) {
        self.fx.server.calls();
        let paths = self.paths();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        self.fx.changes(&paths).await;
        assert_eq!(self.fx.server.calls(), Vec::<String>::new());
    }

    pub fn set_state(&self, path: &str, state: EntryState) {
        let mut entry = self.fx.entry(path).expect("entry");
        entry.state = state;
        self.fx.index.upsert_entries(&[entry]).expect("state");
    }
}
