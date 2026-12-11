//! What the settings window and the tray can ask for: the implementation of [`DaemonControl`]. Behaviour:
//! `contracts/14_desktop_daemon/daemon_control.md`.

mod answer;
mod lists;
mod new_pair;
mod server;
mod settings;
mod status;
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod tests;

use std::sync::Arc;
use std::time::Duration;

use ipc_schema::{
    ControlError, ControlResult, DaemonControl, DaemonStatus, EscapedPage, FolderEntry, FolderPage,
    HoldDecision, ListEntriesParams, ListServerFoldersParams, LoginPrompt, LoginStartParams,
    LoginState, LogoutOutcome, NodeId, PageToken, PairId, PairIdParams, PairSpec, PairView,
    ProblemPage, ResolveHoldParams, SetServerParams, Settings, SettingsPatch, SkippedPage,
    StatusSink, UpdatePairParams, UpdateView,
};
use sc_clock::{Clock, rfc3339};
use sync_core_proto::{NodeKind, PageToken as ListingToken};
use tokio::sync::{Mutex as AsyncMutex, watch};
use uuid::Uuid;

use crate::auth::{Session, SignInServer};
use crate::autostart::Autostart;
use crate::delete_guard::{DeleteGuard, GuardError, Resolution};
use crate::local_changes::Rules;
use crate::local_index::{IndexError, LocalIndexStore, Pair, PairState};
use crate::pair_worker::PairServer;
use crate::pairs::Pairs;
use crate::platform_fs::PlatformFs;
use answer::{
    blocking, connect_error, guard_error, in_time, internal, login_error, no_server, sync_error,
};
use lists::Listed;
pub use server::{Connect, Connection, NoServer, Pace, Server};
use settings::Stored;
use status::{Subscribers, view};

/// Changes that no method made, such as a counter that goes up file by file, reach the subscribers at most this often.
const EVENT_GAP: Duration = Duration::from_secs(1);

pub struct ControlSetup<F, S> {
    pub fs: Arc<F>,
    pub index: Arc<LocalIndexStore>,
    pub guard: Arc<DeleteGuard>,
    pub clock: Arc<dyn Clock>,
    pub session: Arc<Session>,
    pub pairs: Arc<Pairs<F, S>>,
    pub autostart: Arc<dyn Autostart>,
    /// The update that is ready to be installed.
    pub update: watch::Receiver<Option<UpdateView>>,
}

struct Current {
    stored: Stored,
    /// As the system said; `None` until it was asked.
    autostart: Option<bool>,
}

pub struct Control<F, C: Connect> {
    setup: ControlSetup<F, C::Server>,
    connection: Arc<Connection<C>>,
    settings: AsyncMutex<Current>,
    /// One change of the pairs at a time.
    pairs_turn: AsyncMutex<()>,
    /// One change of the server or the sign-in at a time.
    account_turn: AsyncMutex<()>,
    subscribers: Subscribers,
}

impl<F: PlatformFs + 'static, C: Connect> Control<F, C> {
    pub fn new(setup: ControlSetup<F, C::Server>, connector: C) -> Result<Self, IndexError> {
        let stored = Stored::load(&setup.index)?;
        let connection = Connection::new(connector, Arc::clone(&setup.index), stored.pace())?;
        Ok(Self {
            setup,
            connection: Arc::new(connection),
            settings: AsyncMutex::new(Current {
                stored,
                autostart: None,
            }),
            pairs_turn: AsyncMutex::default(),
            account_turn: AsyncMutex::default(),
            subscribers: Subscribers::default(),
        })
    }

    pub fn connection(&self) -> Arc<Connection<C>> {
        Arc::clone(&self.connection)
    }

    /// Whether the tray icon is wanted, as it was set before this start.
    pub async fn wants_tray(&self) -> bool {
        self.settings.lock().await.stored.tray
    }

    /// Starts every stored pair. One that cannot start is in the log, and the others go on.
    pub async fn start_pairs(&self, server: &Arc<C::Server>) -> ControlResult<()> {
        let _turn = self.pairs_turn.lock().await;
        for pair in self.on_index(LocalIndexStore::pairs).await? {
            if let Err(error) = self.setup.pairs.start(&pair, Arc::clone(server)) {
                tracing::error!(pair_id = pair.id, %error, "the pair cannot start");
            }
        }
        Ok(())
    }

    /// Tells the subscribers what changed without a call of a method. Ends when the clock shuts down.
    pub async fn run(&self) {
        let mut index = self.setup.index.changes();
        let mut fronts = self.setup.pairs.changes();
        let mut session = self.setup.session.changes();
        let mut update = self.setup.update.clone();
        loop {
            // The senders of the first three are part of `self`. Without an updater there are no updates.
            tokio::select! {
                _ = index.changed() => {}
                _ = fronts.changed() => {}
                _ = session.changed() => {}
                Ok(()) = update.changed() => {}
            }
            self.publish().await;
            let now = self.setup.clock.monotonic();
            let next = now.checked_add(EVENT_GAP).unwrap_or(now);
            let slept = self.setup.clock.sleep_until_monotonic(next).await;
            if slept.is_err() {
                return;
            }
        }
    }

    /// The server of the signed-in account.
    async fn server(&self) -> ControlResult<Arc<C::Server>> {
        self.require_sign_in()?;
        self.connected().await
    }

    async fn connected(&self) -> ControlResult<Arc<C::Server>> {
        let connected = self.connection.get().await;
        connected.map_err(|error| no_server(self.connection.url().as_deref(), &error))
    }

    fn require_sign_in(&self) -> ControlResult<()> {
        match self.setup.session.login_status() {
            LoginState::Approved => Ok(()),
            _ => Err(ControlError::NotSignedIn),
        }
    }

    async fn on_index<T: Send + 'static>(
        &self,
        work: impl FnOnce(&LocalIndexStore) -> Result<T, IndexError> + Send + 'static,
    ) -> ControlResult<T> {
        let index = Arc::clone(&self.setup.index);
        blocking(move || work(&index).map_err(|error| internal(&error))).await
    }

    async fn on_guard<T: Send + 'static>(
        &self,
        work: impl FnOnce(&DeleteGuard) -> Result<T, GuardError> + Send + 'static,
    ) -> ControlResult<T> {
        let guard = Arc::clone(&self.setup.guard);
        blocking(move || work(&guard).map_err(|error| guard_error(&error))).await
    }

    async fn pair(&self, id: PairId) -> ControlResult<Pair> {
        let pair = self.on_index(move |index| index.get_pair(id.0)).await?;
        pair.ok_or(ControlError::UnknownPair)
    }

    /// One page over the pair, or over all.
    async fn list<T: serde::Serialize + Send + 'static>(
        &self,
        params: ListEntriesParams,
        of_pair: impl Fn(
            &LocalIndexStore,
            i64,
            &crate::local_changes::FrontStatus,
        ) -> Result<Listed<T>, IndexError>
        + Send
        + 'static,
    ) -> ControlResult<(Vec<T>, Option<PageToken>)> {
        let only = match params.pair_id {
            Some(id) => Some(self.pair(id).await?.id),
            None => None,
        };
        let fronts = self.setup.pairs.fronts();
        let index = Arc::clone(&self.setup.index);
        blocking(move || {
            let mut all = Listed::new();
            for pair in index.pairs().map_err(|error| internal(&error))? {
                if only.is_some_and(|only| only != pair.id) {
                    continue;
                }
                let front = fronts.get(&pair.id).cloned().unwrap_or_default();
                let listed = of_pair(&index, pair.id, &front).map_err(|error| internal(&error))?;
                all.extend(listed);
            }
            let page = lists::page(all, params.page.as_ref());
            page.ok_or_else(|| internal(&"a page token that is not from here"))
        })
        .await
    }

    /// The setting as the system has it, or off when it cannot say.
    async fn autostart(&self, current: &mut Current) -> bool {
        if let Some(on) = current.autostart {
            return on;
        }
        let autostart = Arc::clone(&self.setup.autostart);
        // Not a failed call: the window shows "off", and asking again is free.
        match blocking(move || Ok(autostart.is_on())).await {
            Ok(Ok(on)) => {
                current.autostart = Some(on);
                on
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "the start at sign-in cannot be read; shown as off");
                false
            }
            Err(_) => false,
        }
    }
}

impl<F: PlatformFs + 'static, C: Connect> DaemonControl for Control<F, C> {
    async fn status(&self) -> ControlResult<DaemonStatus> {
        self.make_status().await
    }

    async fn set_server(&self, params: SetServerParams) -> ControlResult<()> {
        let _turn = self.account_turn.lock().await;
        let session = &self.setup.session;
        if session.login_status() == LoginState::Approved {
            return Err(ControlError::SignedIn);
        }
        let url = params.url.trim().to_owned();
        let client = in_time(self.setup.clock.as_ref(), async {
            let client = self.connection.try_address(&url).await;
            client.map_err(|error| connect_error(&url, &error))
        })
        .await?;
        if session.login_status() == LoginState::Approved {
            return Err(ControlError::SignedIn);
        }
        // The token of the old server must not go to the new one: a sign-in may be going, and a token that the
        // old server refused is still stored.
        let ended = session.logout(None).await;
        ended.map_err(|error| login_error(session, &error))?;
        let replaced = self.connection.replace(url, client).await;
        replaced.map_err(|error| internal(&error))?;
        self.publish().await;
        Ok(())
    }

    async fn list_server_folders(
        &self,
        params: ListServerFoldersParams,
    ) -> ControlResult<FolderPage> {
        let page = in_time(self.setup.clock.as_ref(), async {
            let server = self.server().await?;
            let parent = match params.parent {
                Some(id) => {
                    Uuid::parse_str(id.as_str()).map_err(|_| ControlError::UnknownFolder)?
                }
                None => {
                    let root = server.root_node().await;
                    let root = root.map_err(|error| sync_error(&self.setup.session, &error))?;
                    root.node_id
                }
            };
            let after = params.page.map(|token| ListingToken(token.0));
            let page = server.list_children(parent, after).await;
            page.map_err(|error| sync_error(&self.setup.session, &error))
        })
        .await?;
        let folders = page.items.into_iter();
        let folders = folders.filter(|item| item.kind == NodeKind::Folder);
        let items = folders.map(|item| {
            let node_id = NodeId::parse(&item.node_id.to_string());
            Ok(FolderEntry {
                node_id: node_id.map_err(|error| internal(&error))?,
                name: item.name,
            })
        });
        Ok(FolderPage {
            items: items.collect::<ControlResult<_>>()?,
            next: page.next.map(|token| PageToken(token.0)),
        })
    }

    async fn list_pairs(&self) -> ControlResult<Vec<PairView>> {
        self.require_sign_in()?;
        let pairs = self.on_index(LocalIndexStore::pairs).await?;
        pairs.into_iter().map(view).collect()
    }

    async fn add_pair(&self, spec: PairSpec) -> ControlResult<PairId> {
        self.require_sign_in()?;
        let _turn = self.pairs_turn.lock().await;
        let id = self.new_pair(spec).await?;
        self.publish().await;
        Ok(PairId(id))
    }

    async fn update_pair(&self, params: UpdatePairParams) -> ControlResult<()> {
        let _turn = self.pairs_turn.lock().await;
        let pair = self.pair(params.pair_id).await?;
        let Some(text) = params.patch.rules_text else {
            return Ok(());
        };
        let rules = Rules::parse(&text, pair.case_insensitive)
            .map_err(|error| ControlError::RulesInvalid { line: error.line })?;
        self.on_index(move |index| index.set_rules(pair.id, &text))
            .await?;
        self.setup.pairs.set_rules(pair.id, rules);
        self.publish().await;
        Ok(())
    }

    /// The files stay where they are, here and on the server.
    async fn remove_pair(&self, params: PairIdParams) -> ControlResult<()> {
        let _turn = self.pairs_turn.lock().await;
        let id = self.pair(params.pair_id).await?.id;
        self.setup.pairs.stop(id);
        self.on_index(move |index| index.remove_pair(id)).await?;
        self.publish().await;
        Ok(())
    }

    async fn pause(&self, params: PairIdParams) -> ControlResult<()> {
        let _turn = self.pairs_turn.lock().await;
        let id = params.pair_id.0;
        self.on_guard(move |guard| guard.pause(id)).await?;
        self.publish().await;
        Ok(())
    }

    async fn resume(&self, params: PairIdParams) -> ControlResult<()> {
        let _turn = self.pairs_turn.lock().await;
        let id = params.pair_id.0;
        self.on_guard(move |guard| guard.resume(id)).await?;
        self.publish().await;
        Ok(())
    }

    async fn list_skipped(&self, params: ListEntriesParams) -> ControlResult<SkippedPage> {
        let of_pair =
            |_: &LocalIndexStore, id, front: &_| -> Result<_, _> { Ok(lists::skipped(id, front)) };
        let (items, next) = self.list(params, of_pair).await?;
        Ok(SkippedPage { items, next })
    }

    async fn list_escaped(&self, params: ListEntriesParams) -> ControlResult<EscapedPage> {
        let of_pair = |index: &LocalIndexStore, id, _: &_| lists::escaped(index, id);
        let (items, next) = self.list(params, of_pair).await?;
        Ok(EscapedPage { items, next })
    }

    async fn list_problems(&self, params: ListEntriesParams) -> ControlResult<ProblemPage> {
        let (items, next) = self.list(params, lists::problems).await?;
        Ok(ProblemPage { items, next })
    }

    async fn get_settings(&self) -> ControlResult<Settings> {
        let mut current = self.settings.lock().await;
        let autostart = self.autostart(&mut current).await;
        Ok(current.stored.view(autostart))
    }

    async fn set_settings(&self, patch: SettingsPatch) -> ControlResult<Settings> {
        let mut current = self.settings.lock().await;
        let stored = current.stored.with(&patch)?;
        // The only one that can fail goes first.
        if let Some(on) = patch.autostart {
            let autostart = Arc::clone(&self.setup.autostart);
            current.autostart = None;
            blocking(move || autostart.set(on).map_err(|error| internal(&error))).await?;
            current.autostart = Some(on);
        }
        if stored != current.stored {
            self.on_index(move |index| stored.save(index)).await?;
            current.stored = stored;
            self.connection.set_pace(stored.pace());
        }
        let autostart = self.autostart(&mut current).await;
        Ok(stored.view(autostart))
    }

    async fn resolve_hold(&self, params: ResolveHoldParams) -> ControlResult<()> {
        let _turn = self.pairs_turn.lock().await;
        let pair = self.pair(params.pair_id).await?;
        if pair.state != PairState::HoldMassDelete {
            return Err(ControlError::NoSuchHold);
        }
        // What is released here has to go somewhere, or it would be held again.
        if !self.setup.pairs.is_running(pair.id) {
            self.require_sign_in()?;
            return Err(ControlError::ServerUnreachable);
        }
        let decision: HoldDecision = params.decision;
        let resolution = self
            .on_guard(move |guard| guard.resolve(pair.id, decision))
            .await?;
        // Before the pair is active again: it would look at the same deletes and hold them once more.
        let passed_on = match resolution {
            Resolution::Release(held) => self.setup.pairs.release(pair.id, held),
            Resolution::Restore(held) => {
                let restored = self.setup.pairs.restore(pair.id, held).await;
                restored.map_err(|error| internal(&error))?
            }
        };
        if !passed_on {
            return Err(ControlError::ServerUnreachable);
        }
        self.on_guard(move |guard| guard.end_hold(pair.id)).await?;
        self.publish().await;
        Ok(())
    }

    async fn login_start(&self, params: LoginStartParams) -> ControlResult<LoginPrompt> {
        let _turn = self.account_turn.lock().await;
        let session = &self.setup.session;
        let started = in_time(self.setup.clock.as_ref(), async {
            let api = self.connected().await?.api();
            let url = self.connection.url().ok_or(ControlError::ServerNotSet)?;
            let server = SignInServer { url, api };
            let started = session.login_start(Some(&server), &params.device_name);
            started.await.map_err(|error| login_error(session, &error))
        })
        .await?;
        self.publish().await;
        Ok(LoginPrompt {
            verification_url: started.verification_url,
            user_code: started.user_code,
            expires_at: rfc3339(started.expires_at),
        })
    }

    async fn login_status(&self) -> ControlResult<LoginState> {
        Ok(self.setup.session.login_status())
    }

    async fn logout(&self) -> ControlResult<LogoutOutcome> {
        let _turn = self.account_turn.lock().await;
        let session = &self.setup.session;
        let api = self.connection.client().borrow().clone();
        let outcome = session.logout(api.map(Server::api)).await;
        let outcome = outcome.map_err(|error| login_error(session, &error))?;
        self.publish().await;
        Ok(outcome)
    }

    async fn subscribe(&self, sink: Arc<dyn StatusSink>) -> ControlResult<()> {
        self.add_subscriber(&sink).await
    }
}
