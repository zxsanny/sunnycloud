mod feed;
mod resync;
mod stops;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ipc_schema::LoginState;
use sc_clock::SystemClock;
use sync_core_proto::Cursor;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::{FeedLoop, FeedPair, FeedPairs};
use crate::auth::token_store::{Token, TokenStore, TokenStoreError};
use crate::auth::{LoginTiming, Session, SessionDeps, SystemBrowser};
use crate::change_applier::tests::applier_setup;
use crate::delete_guard::SENTINEL_NAME;
use crate::pair_worker::tests::server::{FakeServer, ROOT};
use crate::pair_worker::tests::{Fixture, LARGE, SMALL, another_pair, fixture};
use crate::platform_fs::TEMP_PREFIX;
use crate::platform_fs::fake::FakeFs;

const WAIT: Duration = Duration::from_millis(50);
const SOON: Duration = Duration::from_secs(10);

/// Keeps one token in memory.
struct OneToken(Mutex<Option<Token>>);

impl TokenStore for OneToken {
    fn load(&self, _account: Uuid) -> Result<Option<Token>, TokenStoreError> {
        let token = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(token.clone())
    }

    fn save(&self, _account: Uuid, token: &Token) -> Result<(), TokenStoreError> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(token.clone());
        Ok(())
    }

    fn delete(&self, _account: Uuid) -> Result<(), TokenStoreError> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

/// One signed-in computer with two pairs, `a` and `b`, each with a server folder of its own.
struct Computer {
    a: Fixture,
    b: Fixture,
    server: Arc<FakeServer>,
    session: Arc<Session>,
    pairs: Arc<FeedPairs<FakeFs, FakeServer>>,
    rescans: Arc<AtomicU32>,
    feed: Option<JoinHandle<()>>,
}

/// Both pairs are synced and the cursor is at the head.
async fn computer() -> Computer {
    let computer = without_cursor().await;
    computer.is_up_to_date();
    computer
}

async fn without_cursor() -> Computer {
    let mut a = fixture();
    let top = a.server.add_folder(ROOT, "other folder");
    let b = another_pair(&a, top);
    // The first pair is not the root here, or every file of the second one would be in both.
    let top = a.server.add_folder(ROOT, "folder");
    a = another_pair(&a, top);
    let token = Token::new("a token".to_owned());
    let session = Arc::new(Session::new(SessionDeps {
        store: Arc::new(OneToken(Mutex::new(Some(token)))),
        account: Uuid::nil(),
        browser: Arc::new(SystemBrowser),
        clock: Arc::new(SystemClock::new()),
        timing: LoginTiming::default(),
    }));
    session.restore().await.expect("signed in");
    let computer = Computer {
        server: Arc::clone(&a.server),
        session,
        pairs: Arc::default(),
        rescans: Arc::default(),
        feed: None,
        a,
        b,
    };
    for pair in [&computer.a, &computer.b] {
        let rescans = Arc::clone(&computer.rescans);
        computer
            .pairs
            .add(FeedPair::new(applier_setup(pair), move || {
                rescans.fetch_add(1, Ordering::Relaxed);
            }));
    }
    computer
}

impl Computer {
    /// What the feed says until now is nothing new.
    fn is_up_to_date(&self) {
        self.a.index.set_cursor(self.server.head()).expect("cursor");
    }

    fn start(&mut self) {
        let feed = FeedLoop {
            server: Arc::clone(&self.server),
            index: Arc::clone(&self.a.index),
            session: Arc::clone(&self.session),
            clock: Arc::new(SystemClock::new()),
            pairs: Arc::clone(&self.pairs),
            wait: WAIT,
        };
        self.feed = Some(tokio::spawn(feed.run()));
    }

    /// The daemon is killed.
    async fn kill(&mut self) {
        if let Some(feed) = self.feed.take() {
            feed.abort();
            assert!(feed.await.is_err_and(|error| error.is_cancelled()));
        }
    }

    /// The loop ended by itself.
    async fn ended(&mut self) {
        let feed = self.feed.take().expect("running");
        let ended = timeout(SOON, feed).await.expect("the loop ends soon");
        ended.expect("no panic");
    }

    fn cursor(&self) -> Option<Cursor> {
        self.a.index.cursor().expect("cursor")
    }

    /// Both pairs have what the server has, and nothing is left to apply.
    fn is_settled(&self) -> bool {
        let rows = |pair: &Fixture| pair.index.kept_rows(pair.pair_id).expect("rows").len();
        self.cursor() == Some(self.server.head())
            && [&self.a, &self.b]
                .iter()
                .all(|pair| rows(pair) == 0 && files(pair) == on_server(pair))
    }

    async fn settles(&self) {
        until("the pairs have what the server has", || self.is_settled()).await;
    }
}

async fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let waits = async {
        while !is_so() {
            sleep(Duration::from_millis(2)).await;
        }
    };
    assert!(timeout(SOON, waits).await.is_ok(), "never: {what}");
}

fn files(pair: &Fixture) -> BTreeMap<String, Vec<u8>> {
    let paths = pair.fs.paths().into_iter();
    paths
        .filter(|path| {
            path != SENTINEL_NAME && path != "unrelated" && !path.starts_with(TEMP_PREFIX)
        })
        .filter_map(|path| Some((path.clone(), pair.fs.read(&path)?)))
        .collect()
}

fn on_server(pair: &Fixture) -> BTreeMap<String, Vec<u8>> {
    pair.server.files_below(pair.top)
}
