//! `BackupCore`, the one object Kotlin and Swift hold (`backup_core.md` § `BackupCore` methods): the server check, the
//! sign-in, the backup run, the status read and `cancel`.

use std::future::poll_fn;
use std::path::Path;
use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use sc_clock::SystemClock;
use sc_config::Secret;
use sync_core::{Credential, CredentialProvider, HttpSyncClient, SyncError};
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::api::{BackupApi, SessionApi};
use crate::backup::Backup;
use crate::checkpoint::{AssetStore, CheckpointDb, DbError, StoredError};
use crate::config::AndroidConfig;
use crate::error::BackupError;
use crate::outcome::{BackupOutcome, RunContext, RunError, SkipReason};
use crate::server::{
    Connector, HttpConnector, NoCredential, backup_error, client_settings, sync_config,
};
use crate::session::{SessionCredentials, SessionKeeper, SessionStore, StoredSession};
use crate::source::AssetSource;
use crate::status::BackupStatus;
use crate::trust::{ServerCheck, ServerTrust, TrustStore};

const CHECKPOINT_FILE: &str = "checkpoint.db";

/// The connected client of the signed-in session. The process has one, because the single-flight refresh is the
/// client's own: two clients could rotate the same tokens at once.
struct Connected {
    server_url: String,
    /// The root folder of the account.
    account_root: Uuid,
    api: Arc<dyn SessionApi>,
    credentials: Arc<SessionCredentials>,
    backup: Arc<Backup>,
}

#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct BackupCore {
    db: Arc<CheckpointDb>,
    assets: AssetStore,
    client_version: String,
    connector: Arc<dyn Connector>,
    trust: Arc<dyn TrustStore>,
    keeper: Arc<SessionKeeper>,
    connected: Mutex<Option<Arc<Connected>>>,
    /// Held while `connected` is being made, so two callers make one client.
    connecting: tokio::sync::Mutex<()>,
    /// The run `cancel` reaches.
    backup: Mutex<Option<Arc<Backup>>>,
    /// Held for a whole run. A change of the session waits for it, so no run outlives its sign-in.
    run: tokio::sync::Mutex<()>,
    /// How often `cancel` was called: a run that is still connecting has no `Backup` to cancel yet.
    cancels: AtomicU64,
}

fn lock<T>(slot: &Mutex<T>) -> MutexGuard<'_, T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

fn client_of(connected: &Connected) -> Result<Arc<HttpSyncClient>, BackupError> {
    let client = Arc::clone(&connected.api).sync_client();
    client.ok_or(BackupError::ServerUnreachable)
}

fn checkpoint_failed(cause: DbError) -> BackupError {
    error!(error = %cause, "the checkpoint could not be used");
    BackupError::CheckpointUnavailable
}

impl BackupCore {
    /// `new` with the checkpoint and the server connection given, for the host-free tests.
    pub fn with_connector(
        db: Arc<CheckpointDb>,
        client_version: String,
        sessions: Arc<dyn SessionStore>,
        connector: Arc<dyn Connector>,
        trust: Arc<dyn TrustStore>,
    ) -> Arc<Self> {
        Arc::new(Self {
            assets: AssetStore::new(Arc::clone(&db)),
            db,
            client_version,
            connector,
            trust,
            keeper: SessionKeeper::new(sessions),
            connected: Mutex::new(None),
            connecting: tokio::sync::Mutex::new(()),
            backup: Mutex::new(None),
            run: tokio::sync::Mutex::new(()),
            cancels: AtomicU64::new(0),
        })
    }

    /// Makes `backup` the run `cancel` reaches.
    pub fn attach(&self, backup: Arc<Backup>) {
        *lock(&self.backup) = Some(backup);
    }

    /// The client of the stored session, connected on first use. The checkpoint then belongs to its account.
    async fn connected(&self) -> Result<Arc<Connected>, BackupError> {
        let _turn = self.connecting.lock().await;
        let cached = lock(&self.connected).clone();
        if let Some(connected) = cached {
            if let Some(trust) = self.trust_in(&*connected.api) {
                self.note_trust(trust)?;
                return Ok(connected);
            }
            // The user took the certificate off the phone. An open or resumed connection does not check it again, so
            // only a new client may go on.
            self.disconnect();
        }
        let (session, credentials) = self.keeper.open()?;
        let settings = client_settings(&session.server_url, &self.client_version)
            .ok_or(BackupError::ServerUnreachable)?;
        let (api, trust) = self
            .connect(&session.server_url, Arc::clone(&credentials) as _)
            .await?;
        let account = match api.account().await {
            Ok(account) => account,
            Err(error) => return Err(self.request_failed(&credentials, error)?),
        };
        let new_id = sc_ids::new_id(&SystemClock::new());
        let device_id = self
            .db
            .bind_account(account.root_node_id, &session.device_label, new_id)
            .map_err(checkpoint_failed)?;
        self.assets
            .set_account_name(&account.display_name)
            .map_err(checkpoint_failed)?;
        self.note_trust(trust)?;
        let backup = Arc::new(Backup::new(
            Arc::clone(&api) as Arc<dyn BackupApi>,
            Arc::clone(&self.db),
            AndroidConfig::from_settings(&settings),
            device_id,
            session.device_label,
        ));
        self.attach(Arc::clone(&backup));
        let connected = Arc::new(Connected {
            server_url: session.server_url,
            account_root: account.root_node_id,
            api,
            credentials,
            backup,
        });
        *lock(&self.connected) = Some(Arc::clone(&connected));
        Ok(connected)
    }

    /// Only `server-info`, which needs no credential, was asked for when the trust is checked.
    async fn connect(
        &self,
        server_url: &str,
        credentials: Arc<dyn CredentialProvider>,
    ) -> Result<(Arc<dyn SessionApi>, ServerTrust), BackupError> {
        let config =
            sync_config(server_url, &self.client_version).ok_or(BackupError::ServerUnreachable)?;
        let api = self
            .connector
            .connect(config, credentials)
            .await
            .map_err(backup_error)?;
        let trust = self.trust_in(&*api).ok_or(BackupError::ServerUnreachable)?;
        Ok((api, trust))
    }

    /// `None` when the phone does not trust the server's certificate (any more).
    fn trust_in(&self, api: &dyn SessionApi) -> Option<ServerTrust> {
        let Some(shown) = api.server_certificates() else {
            return Some(ServerTrust::System);
        };
        self.trust
            .trust_of(shown.host, shown.chain)
            .inspect_err(|error| warn!(%error, "the trust store refused the server"))
            .ok()
    }

    fn note_trust(&self, trust: ServerTrust) -> Result<(), BackupError> {
        self.assets
            .set_server_trust(trust.as_text())
            .map_err(checkpoint_failed)
    }

    /// The status says why a run that got no connection did nothing, and no longer what stopped the run before. The
    /// next run that gets one clears it.
    fn not_connected(&self, error: BackupError) -> BackupError {
        if error != BackupError::ServerUnreachable {
            return error;
        }
        let correlation_id = sc_ids::new_id(&SystemClock::new()).to_string();
        warn!(%correlation_id, "the run got no connection to the server");
        let stored = self.assets.begin_run().and_then(|()| {
            self.assets.set_last_error(&StoredError {
                message: error.to_string(),
                correlation_id,
            })
        });
        stored.map_or_else(checkpoint_failed, |()| error)
    }

    /// The typed error of a failed request. A refused session is signed out here, so the host shows the sign-in; the
    /// `Err` says that the store could not even be cleared.
    fn request_failed(
        &self,
        credentials: &SessionCredentials,
        error: SyncError,
    ) -> Result<BackupError, BackupError> {
        if error == SyncError::Unauthorized {
            self.disconnect();
            credentials.rejected()?;
        }
        Ok(BackupError::of_request(error))
    }

    fn disconnect(&self) {
        *lock(&self.connected) = None;
        *lock(&self.backup) = None;
    }

    /// Drops `cancelled`, unless another client took its place already.
    fn replace(&self, cancelled: &Arc<Connected>) {
        let current = lock(&self.connected).clone();
        if current.is_some_and(|current| Arc::ptr_eq(&current, cancelled)) {
            self.disconnect();
        }
    }

    /// Ends the run in progress and answers once it is over; no other starts while the guard is held.
    async fn stop_runs(&self) -> tokio::sync::MutexGuard<'_, ()> {
        let mut turn = pin!(self.run.lock());
        // In the queue before the cancel: a run that starts in between would not see it.
        if let Poll::Ready(guard) = poll_fn(|cx| Poll::Ready(turn.as_mut().poll(cx))).await {
            return guard;
        }
        self.cancel();
        turn.await
    }

    /// One backup run for the signed-in user, whatever the host. A second caller gets `Skipped(AlreadyRunning)`.
    pub async fn run(
        &self,
        ctx: RunContext,
        source: Arc<dyn AssetSource>,
    ) -> Result<BackupOutcome, BackupError> {
        let trigger = ctx.trigger;
        let ended = self.run_once(ctx, source).await;
        match &ended {
            Ok(outcome) => {
                let pending = self.assets.pending_count().ok();
                info!(?trigger, ?outcome, ?pending, "the run ended");
            }
            Err(error) => info!(?trigger, %error, "the run ended with an error"),
        }
        ended
    }

    async fn run_once(
        &self,
        ctx: RunContext,
        source: Arc<dyn AssetSource>,
    ) -> Result<BackupOutcome, BackupError> {
        let cancels = self.cancels.load(Ordering::Acquire);
        let Ok(_turn) = self.run.try_lock() else {
            return Ok(BackupOutcome::Skipped(SkipReason::AlreadyRunning));
        };
        self.keeper.open()?;
        // Before the client connects: without a network that would fail and hide the reason.
        if let Some(reason) = ctx.network_policy.pause() {
            self.assets.begin_run().map_err(checkpoint_failed)?;
            self.assets
                .set_paused(reason.as_text())
                .map_err(checkpoint_failed)?;
            return Ok(BackupOutcome::Paused(reason));
        }
        let connected = self
            .connected()
            .await
            .map_err(|error| self.not_connected(error))?;
        if self.cancels.load(Ordering::Acquire) != cancels {
            let remaining = self.assets.pending_count().map_err(checkpoint_failed)?;
            return Ok(BackupOutcome::Partial { remaining });
        }
        let ended = connected.backup.run_backup(ctx, source).await;
        if self.cancels.load(Ordering::Acquire) != cancels {
            // A cancelled sync client stays cancelled for good.
            self.replace(&connected);
        }
        match ended {
            Ok(outcome) => Ok(outcome),
            Err(RunError::Sync(error)) => Err(self.request_failed(&connected.credentials, error)?),
            Err(error) => Err(BackupError::of_run(error)),
        }
    }
}

#[cfg_attr(feature = "uniffi", uniffi::export(async_runtime = "tokio"))]
impl BackupCore {
    /// `directory` is the app-private directory; `client_version` is `MAJOR.MINOR.PATCH`, as the server's minimum
    /// client version is compared with it.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(
        directory: String,
        client_version: String,
        sessions: Arc<dyn SessionStore>,
        trust: Arc<dyn TrustStore>,
    ) -> Arc<Self> {
        let db = Arc::new(CheckpointDb::new(
            Path::new(&directory).join(CHECKPOINT_FILE),
        ));
        Self::with_connector(db, client_version, sessions, Arc::new(HttpConnector), trust)
    }

    /// Checks `url` before it is used: `https` only (refused before any socket is opened), reachable, and a
    /// `server-info` this client accepts.
    pub async fn set_server(&self, url: String) -> Result<ServerCheck, BackupError> {
        let (_, trust) = self.connect(&url, Arc::new(NoCredential)).await?;
        Ok(ServerCheck { trust })
    }

    /// Ends a browser sign-in that began at `server_url`: the one-time code and its PKCE verifier become a session in
    /// the host's store. The tokens are never returned.
    pub async fn exchange_code(
        &self,
        server_url: String,
        code: String,
        code_verifier: String,
        device_label: String,
    ) -> Result<(), BackupError> {
        let (api, trust) = self.connect(&server_url, Arc::new(NoCredential)).await?;
        let tokens = api
            .exchange_code(&code, &code_verifier)
            .await
            .map_err(BackupError::of_request)?;
        let _no_run = self.stop_runs().await;
        {
            let _turn = self.connecting.lock().await;
            self.disconnect();
            self.keeper.start(StoredSession {
                server_url,
                device_label,
                credential: Credential {
                    access: Secret::new(tokens.access_token),
                    refresh: Some(Secret::new(tokens.refresh_token)),
                },
            })?;
        }
        // Signed in once the session is stored. The rest is best effort, and the first run does it again: the trust,
        // and the checkpoint moved to this account now, not only at a run that a Wi-Fi-only setting may hold back.
        let bound = async {
            self.note_trust(trust)?;
            self.connected().await.map(drop)
        };
        if let Err(error) = bound.await {
            warn!(%error, "the new session did not connect; its first run binds the account");
        }
        Ok(())
    }

    /// Rotates the tokens now, for a run after a long idle time; otherwise a 401 does it.
    pub async fn refresh(&self) -> Result<(), BackupError> {
        let connected = self.connected().await?;
        match connected.api.refresh().await {
            Ok(()) => Ok(()),
            Err(error) => Err(self.request_failed(&connected.credentials, error)?),
        }
    }

    /// Asks the server to revoke the session and clears the host's store, also when the server cannot be reached. The
    /// only error is a store that could not be cleared: the phone is then still signed in.
    pub async fn sign_out(&self) -> Result<(), BackupError> {
        let _no_run = self.stop_runs().await;
        let _turn = self.connecting.lock().await;
        self.disconnect();
        if let Err(error) = self.revoke().await {
            warn!(%error, "the server did not revoke the session at sign-out");
        }
        self.keeper.end()
    }

    pub fn status(&self) -> Result<BackupStatus, BackupError> {
        BackupStatus::read(&self.assets).map_err(checkpoint_failed)
    }

    /// Ends the run in progress `Partial` and its sync operations `Cancelled`; with no run it does nothing.
    pub fn cancel(&self) {
        self.cancels.fetch_add(1, Ordering::AcqRel);
        let backup = lock(&self.backup).clone();
        if let Some(backup) = backup {
            backup.cancel();
        }
    }
}

/// The signed-in client for another crate of the app's library (the vault, v1.2). It is the backup's own client, so the
/// tokens have one owner; the backup ends it when a run is cancelled, and the next call gets a new one.
#[derive(Clone)]
pub struct SignedIn {
    core: Arc<BackupCore>,
    connected: Arc<Connected>,
    client: Arc<HttpSyncClient>,
}

impl SignedIn {
    pub fn client(&self) -> &HttpSyncClient {
        &self.client
    }

    pub fn server_url(&self) -> &str {
        &self.connected.server_url
    }

    /// The root folder of the account.
    pub fn account_root(&self) -> Uuid {
        self.connected.account_root
    }

    /// What a failed request means for the sign-in: a refused session is signed out, as after a backup.
    pub fn refused(&self, error: SyncError) -> BackupError {
        self.core
            .request_failed(&self.connected.credentials, error)
            .unwrap_or_else(|store| store)
    }
}

impl BackupCore {
    pub async fn signed_in(self: &Arc<Self>) -> Result<SignedIn, BackupError> {
        let mut connected = self.connected().await?;
        let mut client = client_of(&connected)?;
        if client.request_path().check() == Err(SyncError::Cancelled) {
            self.replace(&connected);
            connected = self.connected().await?;
            client = client_of(&connected)?;
        }
        Ok(SignedIn {
            core: Arc::clone(self),
            connected,
            client,
        })
    }

    async fn revoke(&self) -> Result<(), BackupError> {
        let (session, credentials) = self.keeper.open()?;
        let (api, _) = self.connect(&session.server_url, credentials).await?;
        api.sign_out().await.map_err(BackupError::of_request)
    }
}

/// `run` for a foreign host.
#[cfg(feature = "uniffi")]
#[uniffi::export(async_runtime = "tokio")]
impl BackupCore {
    pub async fn run_backup(
        &self,
        ctx: RunContext,
        source: Arc<dyn crate::ffi::ForeignAssetSource>,
    ) -> Result<BackupOutcome, BackupError> {
        self.run(ctx, Arc::new(sync_core::Foreign(source))).await
    }
}

/// Whether the server accepts `label` as a folder name, as it must: the phone's photos go into that folder.
#[cfg_attr(feature = "uniffi", uniffi::export)]
pub fn is_valid_device_label(label: String) -> bool {
    sc_names::validate_name(&label).is_ok()
}
