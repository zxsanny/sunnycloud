//! The server the daemon talks to: its address, and the connected client once the server has answered.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sync_core::{ConnectError, HttpSyncClient, SyncApi, SyncError};
use sync_core_proto::NodeView;
use tokio::sync::{Mutex as AsyncMutex, watch};

use crate::feed_loop::FeedServer;
use crate::local_index::{IndexError, LocalIndexStore};
use crate::locked::locked;
use crate::pair_worker::PairServer;

const URL_KEY: &str = "server.url";

/// A connected client, as the control methods use it.
pub trait Server: PairServer + FeedServer {
    fn root_node(&self) -> impl Future<Output = Result<NodeView, SyncError>> + Send;

    /// How long the server may hold a poll of the feed.
    fn longpoll_wait(&self) -> Duration;

    /// See [`HttpSyncClient::set_pace`].
    fn set_pace(&self, pace: Pace);

    /// For the sign-in and the sign-out.
    fn api(self: Arc<Self>) -> Arc<dyn SyncApi>;
}

impl Server for HttpSyncClient {
    async fn root_node(&self) -> Result<NodeView, SyncError> {
        SyncApi::root_node(self).await
    }

    fn longpoll_wait(&self) -> Duration {
        self.limits().longpoll_wait
    }

    fn set_pace(&self, pace: Pace) {
        Self::set_pace(self, pace.bytes_per_second, pace.hash_cpu_share);
    }

    fn api(self: Arc<Self>) -> Arc<dyn SyncApi> {
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// 0 is no limit.
    pub bytes_per_second: u64,
    /// Percent of one core.
    pub hash_cpu_share: u8,
}

/// Makes a client for an address, after the server has said what it supports.
pub trait Connect: Send + Sync + 'static {
    type Server: Server;

    fn connect(
        &self,
        url: &str,
    ) -> impl Future<Output = Result<Arc<Self::Server>, ConnectError>> + Send;
}

#[derive(Debug, thiserror::Error)]
pub enum NoServer {
    #[error("no server address is set")]
    NotSet,
    #[error(transparent)]
    Connect(#[from] ConnectError),
}

pub struct Connection<C: Connect> {
    connector: C,
    index: Arc<LocalIndexStore>,
    url: Mutex<Option<String>>,
    pace: Mutex<Pace>,
    client: watch::Sender<Option<Arc<C::Server>>>,
    /// One attempt to connect at a time.
    turn: AsyncMutex<()>,
}

impl<C: Connect> Connection<C> {
    pub(super) fn new(
        connector: C,
        index: Arc<LocalIndexStore>,
        pace: Pace,
    ) -> Result<Self, IndexError> {
        Ok(Self {
            connector,
            url: Mutex::new(index.meta_get(URL_KEY)?),
            index,
            pace: Mutex::new(pace),
            client: watch::Sender::new(None),
            turn: AsyncMutex::default(),
        })
    }

    pub fn url(&self) -> Option<String> {
        locked(&self.url).clone()
    }

    /// The client, once there is one; another one after the address was changed.
    pub fn client(&self) -> watch::Receiver<Option<Arc<C::Server>>> {
        self.client.subscribe()
    }

    /// The client, or a try to connect.
    pub async fn get(&self) -> Result<Arc<C::Server>, NoServer> {
        let _turn = self.turn.lock().await;
        let current = self.client.borrow().clone();
        if let Some(client) = current {
            return Ok(client);
        }
        let url = self.url().ok_or(NoServer::NotSet)?;
        let client = self.connector.connect(&url).await?;
        self.put(Arc::clone(&client));
        Ok(client)
    }

    /// The next [`Self::get`] makes a new client. One that was told that the account is not active never asks the
    /// server again.
    pub fn forget(&self) {
        if let Some(old) = self.client.send_replace(None) {
            old.api().cancel();
        }
    }

    /// A client for another address, to be given to [`Self::replace`].
    pub(super) async fn try_address(&self, url: &str) -> Result<Arc<C::Server>, ConnectError> {
        self.connector.connect(url).await
    }

    /// Takes another address. What goes over the old connection is cancelled.
    pub(super) async fn replace(
        &self,
        url: String,
        client: Arc<C::Server>,
    ) -> Result<(), IndexError> {
        let _turn = self.turn.lock().await;
        self.index.meta_set(URL_KEY, &url)?;
        *locked(&self.url) = Some(url);
        self.put(client);
        Ok(())
    }

    pub(super) fn set_pace(&self, pace: Pace) {
        *locked(&self.pace) = pace;
        if let Some(client) = self.client.borrow().as_ref() {
            client.set_pace(pace);
        }
    }

    fn put(&self, client: Arc<C::Server>) {
        client.set_pace(*locked(&self.pace));
        if let Some(old) = self.client.send_replace(Some(client)) {
            old.api().cancel();
        }
    }
}
