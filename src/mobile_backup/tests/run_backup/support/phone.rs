//! A phone of the sign-in tests: a core over the checkpoint of its own directory, the host's session store and trust
//! store, and a server whose account the test can change.

use std::sync::{Arc, Mutex};

use mobile_backup::{BackupCore, BackupError, BackupOutcome, CheckpointDb, Trigger};
use tempfile::TempDir;
use uuid::Uuid;

use super::api::FakeApi;
use super::ctx;
use super::server::{ROOT, Server};
use super::session::{FakeConnector, FakeTrust, MemoryStore};
use super::source::FakeSource;

pub const URL: &str = "https://sunnycloud.test";

pub struct Phone {
    pub dir: TempDir,
    pub core: Arc<BackupCore>,
    pub store: Arc<MemoryStore>,
    pub connector: Arc<FakeConnector>,
    pub trust: Arc<FakeTrust>,
    pub source: Arc<FakeSource>,
    /// The account the server answers for: its files and the id of its root folder.
    pub account: Arc<Mutex<(Arc<Server>, Uuid)>>,
}

impl Phone {
    pub fn new() -> Self {
        let dir = TempDir::new().expect("temp dir");
        let account = Arc::new(Mutex::new((Arc::new(Server::default()), ROOT)));
        let connector = FakeConnector::new(Box::new({
            let account = Arc::clone(&account);
            move || {
                let (server, root) = account.lock().expect("account").clone();
                FakeApi::with_root(server, 50, root)
            }
        }));
        let store = Arc::new(MemoryStore::default());
        let trust = Arc::new(FakeTrust::default());
        let core = Self::core(&dir, &store, &connector, &trust);
        Self {
            dir,
            core,
            store,
            connector,
            trust,
            source: Arc::new(FakeSource::default()),
            account,
        }
    }

    /// A core over the checkpoint of `dir`, as a new process of the app makes it.
    pub fn core(
        dir: &TempDir,
        store: &Arc<MemoryStore>,
        connector: &Arc<FakeConnector>,
        trust: &Arc<FakeTrust>,
    ) -> Arc<BackupCore> {
        BackupCore::with_connector(
            Arc::new(CheckpointDb::new(dir.path().join("checkpoint.db"))),
            "1.0.0".to_owned(),
            Arc::clone(store) as _,
            Arc::clone(connector) as _,
            Arc::clone(trust) as _,
        )
    }

    /// A new process of the app over the same checkpoint and stores: it has no connected client yet.
    pub fn restart(&mut self) {
        self.core = Self::core(&self.dir, &self.store, &self.connector, &self.trust);
    }

    pub async fn sign_in(&self) -> Result<(), BackupError> {
        self.core
            .exchange_code(
                URL.to_owned(),
                "C1".to_owned(),
                "verifier".to_owned(),
                "Pixel 9".to_owned(),
            )
            .await
    }

    pub async fn signed_in() -> Self {
        let phone = Self::new();
        phone.sign_in().await.expect("signed in");
        phone
    }

    pub async fn run(&self) -> Result<BackupOutcome, BackupError> {
        let source = Arc::clone(&self.source);
        self.core.run(ctx(Trigger::FirstSync), source).await
    }

    pub fn files(&self) -> usize {
        self.account.lock().expect("account").0.file_count()
    }
}
