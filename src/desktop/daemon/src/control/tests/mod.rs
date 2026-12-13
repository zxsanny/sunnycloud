mod access;
mod account;
mod events;
mod lists;
mod pairs;
mod settings;

use std::num::NonZeroU32;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ipc_schema::*;
use sc_clock::{ManualClock, MonotonicInstant, SystemClock, Timestamp};
use sync_core::{ConnectError, SyncApi, SyncError};
use sync_core_proto::{NodeKind, NodeView};
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::{Connect, Control, ControlSetup, Pace, Server};
use crate::auth::tests::fake_api::FakeApi;
use crate::auth::tests::{ACCOUNT, RecordingBrowser};
use crate::auth::token_store::{Token, TokenStore, UserFileTokenStore};
use crate::auth::{LoginTiming, Session, SessionDeps};
use crate::autostart::{Autostart, AutostartError};
use crate::delete_guard::DeleteGuard;
use crate::feed_loop::FeedLoop;
use crate::local_index::LocalIndexStore;
use crate::pair_worker::WorkerSetup;
use crate::pair_worker::tests::server::{FakeServer, ROOT};
use crate::pairs::{PairConfig, Pairs, PairsSetup};
use crate::platform_fs::PlatformFs;
use crate::platform_fs::unix::UnixFs;

const URL: &str = "https://cloud.example";
const SOON: Duration = Duration::from_secs(10);
/// So many deletes at once are held.
const THRESHOLD: u32 = 3;

/// What the fake server needs besides its files.
pub(crate) struct Extras {
    api: Arc<FakeApi>,
    paces: Mutex<Vec<Pace>>,
}

impl Default for Extras {
    fn default() -> Self {
        let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(0)));
        Self {
            api: Arc::new(FakeApi::new(clock, 5)),
            paces: Mutex::default(),
        }
    }
}

impl Server for FakeServer {
    async fn root_node(&self) -> Result<NodeView, SyncError> {
        self.answers()?;
        Ok(NodeView {
            node_id: ROOT,
            parent_id: None,
            kind: NodeKind::Folder,
            name: String::new(),
            current_revision: None,
        })
    }

    fn longpoll_wait(&self) -> Duration {
        Duration::from_millis(50)
    }

    fn set_pace(&self, pace: Pace) {
        self.extras.paces.lock().expect("paces").push(pace);
    }

    fn api(self: Arc<Self>) -> Arc<dyn SyncApi> {
        Arc::clone(&self.extras.api) as Arc<dyn SyncApi>
    }
}

pub(crate) type Answer = Result<Arc<FakeServer>, ConnectError>;

/// The same answer for every address.
pub(crate) struct Network(Arc<Mutex<Answer>>);

impl Connect for Network {
    type Server = FakeServer;

    async fn connect(&self, _url: &str) -> Answer {
        self.0.lock().expect("network").clone()
    }
}

/// The start at sign-in as the system has it.
#[derive(Default)]
pub(crate) struct FakeAutostart {
    on: AtomicBool,
    refuses: AtomicBool,
}

impl Autostart for FakeAutostart {
    fn is_on(&self) -> Result<bool, AutostartError> {
        Ok(self.on.load(Ordering::SeqCst))
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err(AutostartError::Refused("no".to_owned()));
        }
        self.on.store(on, Ordering::SeqCst);
        Ok(())
    }
}

pub(crate) struct Daemon<F> {
    pub(crate) control: Arc<Control<F, Network>>,
    pub(crate) fs: Arc<F>,
    pub(crate) server: Arc<FakeServer>,
    pub(crate) network: Arc<Mutex<Answer>>,
    pub(crate) session: Arc<Session>,
    pub(crate) tokens: Arc<UserFileTokenStore>,
    pub(crate) index: Arc<LocalIndexStore>,
    pub(crate) pairs: Arc<Pairs<F, FakeServer>>,
    pub(crate) autostart: Arc<FakeAutostart>,
    pub(crate) _wakes: watch::Sender<Option<MonotonicInstant>>,
    /// Holds the index, the token and the folders of the user.
    pub(crate) dir: TempDir,
}

/// Signed in and connected, on the real disk.
pub(crate) async fn daemon() -> Daemon<UnixFs> {
    let daemon = signed_out(on_disk).await;
    daemon.sign_in().await;
    daemon
}

/// The real disk, with a trash of its own: a test never fills the one of the user.
pub(crate) fn on_disk(dir: &Path) -> UnixFs {
    let data_home = dir.join("data");
    std::fs::create_dir(&data_home).expect("data home");
    UnixFs::new().with_data_home(data_home)
}

/// A server is set, but nobody is signed in. `fs` gets the folder of the test.
pub(crate) async fn signed_out<F: PlatformFs + 'static>(fs: impl FnOnce(&Path) -> F) -> Daemon<F> {
    let daemon = fresh(fs);
    let url = URL.to_owned();
    let set = daemon.control.set_server(SetServerParams { url }).await;
    set.expect("the server is set");
    daemon
}

pub(crate) fn fresh<F: PlatformFs + 'static>(fs: impl FnOnce(&Path) -> F) -> Daemon<F> {
    let dir = TempDir::new().expect("dir");
    let (fs, server) = (Arc::new(fs(dir.path())), Arc::<FakeServer>::default());
    let index = LocalIndexStore::open(&dir.path().join("index")).expect("index");
    let index = Arc::new(index);
    let threshold = NonZeroU32::new(THRESHOLD).expect("not zero");
    let guard = Arc::new(DeleteGuard::new(Arc::clone(&index), threshold));
    let tokens = Arc::new(UserFileTokenStore::new(&dir.path().join("tokens")));
    let session = Arc::new(Session::new(SessionDeps {
        store: Arc::clone(&tokens) as Arc<dyn TokenStore>,
        account: ACCOUNT,
        browser: Arc::new(RecordingBrowser::default()),
        clock: Arc::new(ManualClock::new(Timestamp::from_unix_micros(0))),
        timing: LoginTiming::default(),
    }));
    let wakes = watch::Sender::new(None);
    let pairs = Arc::new(Pairs::new(PairsSetup {
        fs: Arc::clone(&fs),
        index: Arc::clone(&index),
        guard: Arc::clone(&guard),
        clock: Arc::new(SystemClock::new()),
        session: Arc::clone(&session),
        config: config(),
        resumed: wakes.subscribe(),
    }));
    let (network, autostart) = (
        Arc::new(Mutex::new(Ok(Arc::clone(&server)))),
        Arc::<FakeAutostart>::default(),
    );
    let setup = ControlSetup {
        fs: Arc::clone(&fs),
        index: Arc::clone(&index),
        guard,
        clock: Arc::new(SystemClock::new()),
        session: Arc::clone(&session),
        pairs: Arc::clone(&pairs),
        autostart: Arc::clone(&autostart) as Arc<dyn Autostart>,
        update: watch::channel(None).1,
    };
    let control = Control::new(setup, Network(Arc::clone(&network))).expect("control");
    Daemon {
        control: Arc::new(control),
        fs,
        server,
        network,
        session,
        tokens,
        index,
        pairs,
        autostart,
        _wakes: wakes,
        dir,
    }
}

fn config() -> PairConfig {
    PairConfig {
        settle: Duration::from_millis(20),
        rescan_interval: Duration::from_secs(60),
        root_retry: Duration::from_millis(20),
        access_probe: Some(Duration::from_millis(50)),
        worker: WorkerSetup {
            pair_id: 0,
            small_file_max: 16,
            sparse_warn_bytes: u64::MAX,
            gather: Duration::from_millis(5),
            delete_quiet: Duration::from_millis(60),
            retry_base: Duration::from_millis(5),
            retry_max: Duration::from_millis(20),
            lock_retry_initial: Duration::from_millis(50),
            lock_retry_max: Duration::from_millis(200),
        },
    }
}

impl<F: PlatformFs + 'static> Daemon<F> {
    pub(crate) async fn sign_in(&self) {
        let token = Token::new("a token".to_owned());
        self.tokens.save(ACCOUNT, &token).expect("saved");
        self.session.restore().await.expect("signed in");
    }

    /// Reads the feed, as the running daemon does.
    fn start_feed(&self) {
        let feed = FeedLoop {
            server: Arc::clone(&self.server),
            index: Arc::clone(&self.index),
            session: Arc::clone(&self.session),
            clock: Arc::new(SystemClock::new()),
            pairs: self.pairs.feed(),
            wait: Duration::from_millis(50),
        };
        tokio::spawn(feed.run());
    }

    /// A folder of the user.
    pub(crate) fn folder(&self, name: &str) -> String {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(&path).expect("folder");
        path.to_str().expect("a UTF-8 path").to_owned()
    }

    async fn pair_with(&self, root: &str, target: PairTarget) -> ControlResult<PairId> {
        let spec = PairSpec {
            target,
            local_root: root.to_owned(),
            rules_text: String::new(),
        };
        self.control.add_pair(spec).await
    }

    /// A pair of the folder with a new server folder of the same name.
    pub(crate) async fn pair(&self, name: &str) -> PairId {
        let added = self
            .pair_with(&self.folder(name), at_path(name, true))
            .await;
        added.expect("the pair is added")
    }

    pub(crate) async fn status(&self) -> DaemonStatus {
        self.control.status().await.expect("status")
    }

    async fn state(&self, pair: PairId) -> PairState {
        let pairs = self.status().await.pairs;
        let found = pairs.iter().find(|view| view.pair_id == pair);
        found.expect("the pair").state
    }
}

fn at_path(path: &str, create_if_missing: bool) -> PairTarget {
    PairTarget::Path {
        server_path: path.to_owned(),
        create_if_missing,
    }
}

fn at_node(node: Uuid) -> PairTarget {
    PairTarget::NodeId {
        node_id: NodeId::parse(&node.to_string()).expect("an id"),
    }
}

fn id(pair_id: PairId) -> PairIdParams {
    PairIdParams { pair_id }
}

fn every_pair() -> ListEntriesParams {
    ListEntriesParams {
        pair_id: None,
        page: None,
    }
}

pub(crate) fn write(root: &str, name: &str, content: &str) {
    std::fs::write(Path::new(root).join(name), content).expect("written");
}

pub(crate) async fn until(what: &str, mut is_so: impl AsyncFnMut() -> bool) {
    let waits = async {
        while !is_so().await {
            sleep(Duration::from_millis(5)).await;
        }
    };
    assert!(timeout(SOON, waits).await.is_ok(), "never: {what}");
}
