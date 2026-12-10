//! AZ-3971: the real-server legs of the 13 sync core integration tests (IT-13-3, 5, 6, 7, 12, 14, 16, 18) and
//! the sentinel-token and cancellation sweep of ST-13-2, with `HttpSyncClient` against the stack of
//! `tests/run.sh --profile core` (Caddy over HTTP/2 with its internal CA, the api, PostgreSQL, the blob volume).
//!
//! Every case is `#[ignore]`, so a plain `cargo test` never passes by skipping. The driver builds this binary
//! and runs each case in its own process inside a container on the stack's client network:
//! `tests/run.sh --profile core --keep && tests/tools/sync-core-suite.sh`. A case starts from the golden
//! snapshot (group `X`), makes its account by invite and writes its row to `e2e-results/sync-core/report.csv`.
//! Legs whose condition this host lacks (the WAN shaper, the `C-LARGE` runner) are NOT-RUN rows, never passes.

#[path = "../connect_support/mod.rs"]
mod connect_support;
#[path = "../feed_support/mod.rs"]
mod feed_support;
#[path = "../request_support/mod.rs"]
mod request_support;
#[path = "../stack_support/mod.rs"]
mod stack_support;
#[path = "../support/mod.rs"]
mod support;

mod batch;
mod batch_host;
mod large;
mod recovery;
mod sweep;
mod tree;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use bytes::Bytes;
use sc_clock::SystemClock;
use sync_core::{
    DownloadSink, FileSource, HashedFile, HttpSyncClient, MemoryCheckpointStore, SyncApi,
    UploadRequest,
};
use sync_core_proto::{ListingItem, NodeView};
use uuid::Uuid;

use stack_support::{Account, Case, Ctl, StackEnv, fresh_account};

/// One case on a fresh install: its report, the ctl client and the test user.
pub struct Run {
    pub env: StackEnv,
    pub ctl: Ctl,
    pub account: Account,
    pub case: Case,
}

/// The golden snapshot restored, then `subject` signed in by invite.
pub async fn begin(id: &'static str, name: &'static str) -> Run {
    let env = StackEnv::load();
    let case = Case::start(&env, id, name);
    let ctl = Ctl::new(&env);
    // The mock identity provider takes a new user's name of at most 40 letters, digits and dashes.
    let subject = format!("sync-{}", id.to_lowercase());
    let account = fresh_account(&env, &ctl, &subject).await;
    Run {
        env,
        ctl,
        account,
        case,
    }
}

impl Run {
    /// A desktop device token of the test user; the case scans its texts for it at the end.
    pub async fn token(&self, device: &str) -> String {
        let token = self.account.device_token(&self.env, device).await;
        self.case.watch_secret(&token);
        token
    }
}

/// A UUIDv7, as a desktop host makes a `client_key` or a staged key.
pub fn new_key() -> Uuid {
    sc_ids::new_id(&SystemClock::new())
}

pub fn store() -> Arc<MemoryCheckpointStore> {
    Arc::new(MemoryCheckpointStore::new())
}

/// The case's own folder under the root: one folder prefix per case.
pub async fn work_folder(api: &HttpSyncClient, name: &str) -> NodeView {
    let root = api.root_node().await.expect("root node");
    api.create_folder(root.node_id, name)
        .await
        .unwrap_or_else(|error| panic!("folder {name}: {error}"))
}

pub fn upload_request(
    parent: Uuid,
    name: &str,
    source: Arc<dyn FileSource>,
    hashed: HashedFile,
    base_revision: Option<Uuid>,
    client_key: Uuid,
) -> UploadRequest {
    UploadRequest {
        local_key: format!("{name}#{client_key}"),
        parent,
        name: name.to_owned(),
        client_mtime: source.identity().ok().map(|found| found.client_mtime()),
        source,
        hashed,
        base_revision,
        client_key,
        client_meta: None,
        import_hint: false,
    }
}

/// Every item of a folder, page after page; also the number of pages.
pub async fn list_all(api: &HttpSyncClient, folder: Uuid) -> (Vec<ListingItem>, usize) {
    let mut items = Vec::new();
    let mut after = None;
    let mut pages = 0;
    loop {
        let page = api
            .list_children(folder, after.as_ref())
            .await
            .expect("listing page");
        pages += 1;
        items.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => return (items, pages),
        }
    }
}

/// A download target that keeps only where each verified block went.
#[derive(Default)]
pub struct CountingSink {
    writes: Mutex<Vec<(u64, u64)>>,
    finishes: Mutex<Vec<bool>>,
}

impl CountingSink {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn writes(&self) -> Vec<(u64, u64)> {
        self.writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn finishes(&self) -> Vec<bool> {
        self.finishes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Where a resumed download continues: the end of the last verified block.
    pub fn next_offset(&self) -> u64 {
        self.writes().last().map_or(0, |(offset, len)| offset + len)
    }
}

impl DownloadSink for CountingSink {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> io::Result<()> {
        self.writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((offset, bytes.len() as u64));
        Ok(())
    }

    fn finish(&self, verified: bool) -> io::Result<()> {
        self.finishes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(verified);
        Ok(())
    }
}

/// DS-09 written once for the cases that read it (the driver runs this first and deletes the file at the end).
#[test]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
fn prepare_ds_09() {
    let env = StackEnv::load();
    let started = std::time::Instant::now();
    let manifest = stack_support::ds09_prepare(&env.results);
    println!(
        "DS-09 ready in {} ms: {manifest}",
        started.elapsed().as_millis()
    );
}
