//! The sign-in half of the fake: a host store in memory, the token calls of the server, and the connector that gives
//! the core this fake as its client.

use std::sync::{Arc, Mutex};

use mobile_backup::{
    Connector, ServerTrust, SessionApi, SessionStore, SessionStoreError, StoredSession, TrustError,
    TrustStore,
};
use sync_core::{
    BoxFuture, ConnectError, CredentialProvider, ServerCertificates, SyncConfig, SyncError,
};
use sync_core_proto::SessionTokens;
use tokio::sync::Notify;

use super::api::FakeApi;

#[derive(Default)]
pub struct MemoryStore {
    stored: Mutex<Option<StoredSession>>,
    broken: Mutex<bool>,
}

impl MemoryStore {
    /// (server, label, access, refresh)
    pub fn stored(&self) -> Option<(String, String, String, String)> {
        let stored = self.stored.lock().expect("store").clone()?;
        let refresh = stored.credential.refresh.expect("a refresh token");
        Some((
            stored.server_url,
            stored.device_label,
            stored.credential.access.expose().clone(),
            refresh.expose().clone(),
        ))
    }

    pub fn break_writes(&self) {
        *self.broken.lock().expect("broken") = true;
    }

    fn write(&self, value: Option<StoredSession>) -> Result<(), SessionStoreError> {
        if *self.broken.lock().expect("broken") {
            return Err(SessionStoreError::Failed);
        }
        *self.stored.lock().expect("store") = value;
        Ok(())
    }
}

impl SessionStore for MemoryStore {
    fn load(&self) -> Result<Option<StoredSession>, SessionStoreError> {
        Ok(self.stored.lock().expect("store").clone())
    }

    fn save(&self, session: StoredSession) -> Result<(), SessionStoreError> {
        self.write(Some(session))
    }

    fn clear(&self) -> Result<(), SessionStoreError> {
        self.write(None)
    }
}

/// What the token calls answer and what they were asked.
#[derive(Default)]
pub struct TokenCalls {
    pub exchanged: Mutex<Vec<(String, String)>>,
    pub refuse_code: Mutex<bool>,
    pub refresh_error: Mutex<Option<SyncError>>,
    pub sign_outs: Mutex<usize>,
}

/// The phone's trust store: every check gets `answer`.
pub struct FakeTrust {
    pub answer: Mutex<Result<ServerTrust, TrustError>>,
    pub asked: Mutex<Vec<(String, Vec<Vec<u8>>)>>,
}

impl Default for FakeTrust {
    fn default() -> Self {
        Self {
            answer: Mutex::new(Ok(ServerTrust::System)),
            asked: Mutex::default(),
        }
    }
}

impl FakeTrust {
    pub fn answer(&self, answer: Result<ServerTrust, TrustError>) {
        *self.answer.lock().expect("answer") = answer;
    }
}

impl TrustStore for FakeTrust {
    fn trust_of(&self, host: String, chain: Vec<Vec<u8>>) -> Result<ServerTrust, TrustError> {
        self.asked.lock().expect("asked").push((host, chain));
        *self.answer.lock().expect("answer")
    }
}

impl SessionApi for FakeApi {
    fn server_certificates(&self) -> Option<ServerCertificates> {
        Some(ServerCertificates {
            host: "sunnycloud.test".to_owned(),
            chain: vec![b"leaf".to_vec(), b"intermediate".to_vec()],
        })
    }

    fn exchange_code<'a>(
        &'a self,
        code: &'a str,
        code_verifier: &'a str,
    ) -> BoxFuture<'a, Result<SessionTokens, SyncError>> {
        Box::pin(async move {
            let mut exchanged = self.tokens.exchanged.lock().expect("exchanged");
            exchanged.push((code.to_owned(), code_verifier.to_owned()));
            if *self.tokens.refuse_code.lock().expect("refuse") {
                return Err(SyncError::InvalidCode);
            }
            let number = exchanged.len();
            Ok(SessionTokens {
                access_token: format!("access-{number}"),
                refresh_token: format!("refresh-{number}"),
                expires_in: 900,
            })
        })
    }

    fn refresh(&self) -> BoxFuture<'_, Result<(), SyncError>> {
        let error = self.tokens.refresh_error.lock().expect("refresh").clone();
        Box::pin(async move { error.map_or(Ok(()), Err) })
    }

    fn sign_out(&self) -> BoxFuture<'_, Result<(), SyncError>> {
        *self.tokens.sign_outs.lock().expect("sign outs") += 1;
        Box::pin(async { Ok(()) })
    }
}

/// The address a client was connected to, the client, and the credentials it was given.
type Client = (String, Arc<FakeApi>, Arc<dyn CredentialProvider>);
type MakeApi = Box<dyn Fn() -> Arc<FakeApi> + Send + Sync>;

/// Every connection is a new client, as in production.
pub struct FakeConnector {
    make: MakeApi,
    pub clients: Mutex<Vec<Client>>,
    pub unreachable: Mutex<bool>,
    /// A connection waits here, after telling `entered`.
    pub hold: Mutex<Option<Arc<(Notify, Notify)>>>,
}

impl FakeConnector {
    pub fn new(make: MakeApi) -> Arc<Self> {
        Arc::new(Self {
            make,
            clients: Mutex::default(),
            unreachable: Mutex::default(),
            hold: Mutex::default(),
        })
    }

    pub fn last(&self) -> Client {
        self.clients
            .lock()
            .expect("clients")
            .last()
            .expect("a client was connected")
            .clone()
    }

    pub fn count(&self) -> usize {
        self.clients.lock().expect("clients").len()
    }
}

impl Connector for FakeConnector {
    fn connect(
        &self,
        config: SyncConfig,
        credentials: Arc<dyn CredentialProvider>,
    ) -> BoxFuture<'_, Result<Arc<dyn SessionApi>, ConnectError>> {
        Box::pin(async move {
            let hold = self.hold.lock().expect("hold").clone();
            if let Some(hold) = hold {
                hold.0.notify_one();
                hold.1.notified().await;
            }
            if *self.unreachable.lock().expect("unreachable") {
                return Err(ConnectError::Unreachable);
            }
            let api = (self.make)();
            let mut clients = self.clients.lock().expect("clients");
            clients.push((config.server_url, Arc::clone(&api), credentials));
            Ok(api as Arc<dyn SessionApi>)
        })
    }
}
