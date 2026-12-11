use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use sc_clock::{Cancelled, Clock};
use sync_core::SyncError;
use sync_core_proto::RetryPolicy;

use crate::auth::Session;
use crate::control::{Connect, Connection, Control, NoServer, Server};
use crate::feed_loop::FeedLoop;
use crate::local_index::LocalIndexStore;
use crate::pairs::Pairs;
use crate::platform_fs::PlatformFs;

/// A locked keyring may ask the user each time.
const ASK_STORE_AGAIN: Duration = Duration::from_secs(60);

/// Keeps the pairs running while the user is signed in: connects, starts every pair, and reads the feed.
pub struct SignedIn<F, C: Connect> {
    pub control: Arc<Control<F, C>>,
    pub session: Arc<Session>,
    pub index: Arc<LocalIndexStore>,
    pub pairs: Arc<Pairs<F, C::Server>>,
    pub clock: Arc<dyn Clock>,
    /// Between two tries to reach the server.
    pub retry: RetryPolicy,
}

impl<F: PlatformFs + 'static, C: Connect> SignedIn<F, C> {
    /// Ends when the clock shuts down.
    pub async fn run(&self) {
        let Err(Cancelled) = self.serve().await;
        self.pairs.stop_all();
    }

    async fn serve(&self) -> Result<Infallible, Cancelled> {
        self.restore().await?;
        loop {
            if let Some(ended) = self.session.while_signed_in(self.sync()).await {
                ended?;
            }
            self.pairs.stop_all();
            let mut session = self.session.changes();
            let signed_in = session.wait_for(|state| *state == ipc_schema::LoginState::Approved);
            if signed_in.await.is_err() {
                return Err(Cancelled);
            }
        }
    }

    /// Signs in with the stored token. Until the store can be read the user stays signed out, and the token is kept.
    async fn restore(&self) -> Result<(), Cancelled> {
        if self.control.connection().url().is_none() {
            // The index was lost. The token belongs to a server nobody knows any more.
            if let Err(error) = self.session.logout(None).await {
                tracing::warn!(%error, "a token of an unknown server stays in the store");
            }
            return Ok(());
        }
        while let Err(error) = self.session.restore().await {
            tracing::warn!(%error, "the token store cannot be read; trying again");
            self.rest(ASK_STORE_AGAIN).await?;
        }
        Ok(())
    }

    /// Goes on until the clock shuts down.
    async fn sync(&self) -> Result<(), Cancelled> {
        loop {
            let server = self.reach_server().await?;
            if let Err(error) = self.control.start_pairs(&server).await {
                tracing::error!(%error, "the pairs cannot be read; trying again");
                self.rest(self.retry.max).await?;
                continue;
            }
            let feed = FeedLoop {
                wait: server.longpoll_wait(),
                server,
                index: Arc::clone(&self.index),
                session: Arc::clone(&self.session),
                clock: Arc::clone(&self.clock),
                pairs: self.pairs.feed(),
            };
            feed.run().await;
            // It ended without a sign-out: the account is not active, or the clock shuts down.
            self.pairs.stop_all();
            self.control.connection().forget();
            self.rest(self.retry.max).await?;
        }
    }

    /// The connected server, which has shown whose account it is.
    async fn reach_server(&self) -> Result<Arc<C::Server>, Cancelled> {
        let connection = self.control.connection();
        let mut attempts = 0;
        loop {
            let error = match self.try_server(&connection).await {
                Ok(server) => return Ok(server),
                Err(error) => error,
            };
            if let NotReached::Answer(SyncError::AccountNotActive) = error {
                connection.forget();
            }
            attempts += 1;
            if attempts == 1 {
                tracing::warn!(%error, "the server cannot be reached; trying again");
            } else {
                tracing::debug!(%error, attempts, "the server still cannot be reached");
            }
            let mut clients = connection.client();
            tokio::select! {
                rested = self.rest(self.retry.backoff(attempts)) => rested?,
                // A call from the settings window got through.
                Ok(()) = clients.changed() => {}
            }
        }
    }

    async fn try_server(&self, connection: &Connection<C>) -> Result<Arc<C::Server>, NotReached> {
        let server = connection.get().await?;
        let root = server.root_node().await;
        let root = root.inspect_err(|error| self.session.note_sync_error(error))?;
        let index = Arc::clone(&self.index);
        tokio::task::spawn_blocking(move || index.note_account(root.node_id)).await??;
        Ok(server)
    }

    async fn rest(&self, time: Duration) -> Result<(), Cancelled> {
        let now = self.clock.monotonic();
        let until = now.checked_add(time).unwrap_or(now);
        self.clock.sleep_until_monotonic(until).await
    }
}

#[derive(Debug, thiserror::Error)]
enum NotReached {
    #[error(transparent)]
    NoServer(#[from] NoServer),
    #[error(transparent)]
    Answer(#[from] SyncError),
    #[error(transparent)]
    Index(#[from] crate::local_index::IndexError),
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
}
