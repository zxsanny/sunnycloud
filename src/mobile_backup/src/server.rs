//! `set_server`: the address check of `BackupCore` (AC-54). sync-core owns the rules: it refuses `http://` before it
//! opens a socket (unless the debug-only feature `allow-plain-http` is on), then reads and range-checks
//! `GET /api/v1/server-info`. This module only maps its answer to the contract's types.

use std::sync::Arc;

use sc_config::{ClientSettings, ConfigSources, load};
use sync_core::{
    BoxFuture, ConnectError, Credential, CredentialProvider, CredentialUnavailable, HttpSyncClient,
    PersistFailed, SyncConfig,
};
use tracing::{error, warn};

use crate::api::SessionApi;
use crate::error::BackupError;

/// Who vouches for the server's certificate. `UserAdded` is filled by E-27/c12 (`TlsTrustBridge`); until then every
/// checked server reads `System`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ServerTrust {
    System,
    UserAdded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ServerCheck {
    pub trust: ServerTrust,
}

/// `HttpSyncClient::connect` is an associated function, so connecting goes through this seam, as the run loop's calls
/// go through `BackupApi`. `HttpConnector` is the one production implementation.
pub trait Connector: Send + Sync {
    /// Checks the server and answers a client that sends its requests with `credentials`.
    fn connect(
        &self,
        config: SyncConfig,
        credentials: Arc<dyn CredentialProvider>,
    ) -> BoxFuture<'_, Result<Arc<dyn SessionApi>, ConnectError>>;
}

/// `server-info` and the code exchange are public, so the client for them holds no credential.
pub(crate) struct NoCredential;

impl CredentialProvider for NoCredential {
    fn bearer(&self) -> Result<Credential, CredentialUnavailable> {
        Err(CredentialUnavailable)
    }

    fn on_rotated(
        &self,
        _access: sc_config::Secret<String>,
        _refresh: sc_config::Secret<String>,
    ) -> Result<(), PersistFailed> {
        Err(PersistFailed)
    }
}

pub struct HttpConnector;

impl Connector for HttpConnector {
    fn connect(
        &self,
        config: SyncConfig,
        credentials: Arc<dyn CredentialProvider>,
    ) -> BoxFuture<'_, Result<Arc<dyn SessionApi>, ConnectError>> {
        Box::pin(async move {
            let (client, _) = HttpSyncClient::connect(config, credentials).await?;
            Ok(Arc::new(client) as Arc<dyn SessionApi>)
        })
    }
}

/// The client settings: the defaults of the shared key table with the three `sync` keys the build injects.
pub(crate) fn client_settings(url: &str, client_version: &str) -> Option<Arc<ClientSettings>> {
    let mut sources = ConfigSources::default();
    for (name, value) in [
        ("SUNNYCLOUD_SYNC_SERVER_URL", url),
        ("SUNNYCLOUD_SYNC_CLIENT_FAMILY", "android"),
        ("SUNNYCLOUD_SYNC_CLIENT_VERSION", client_version),
    ] {
        sources.env.insert(name.to_owned(), value.to_owned());
    }
    load::<ClientSettings>(&sources)
        .inspect_err(|failure| error!(error = %failure, "the client settings did not load"))
        .ok()
}

/// The `sync` section for `url`.
pub(crate) fn sync_config(url: &str, client_version: &str) -> Option<SyncConfig> {
    let settings = client_settings(url, client_version)?;
    SyncConfig::from_settings(&settings)
        .inspect_err(|failure| error!(error = %failure, "the sync settings did not load"))
        .ok()
}

/// Every refusal of `connect` and the typed error the host gets. Errors the host cannot act on differently (the
/// server's answer is outside what this client accepts, a local setting is wrong) read as unreachable; the cause
/// is logged by sync-core and here.
pub(crate) fn backup_error(error: ConnectError) -> BackupError {
    match error {
        ConnectError::InsecureScheme => BackupError::HttpsRequired,
        ConnectError::UpgradeRequired { message, .. } => BackupError::UpgradeRequired { message },
        ConnectError::InvalidConfig {
            field: "server_url",
        } => BackupError::InvalidServerUrl,
        ConnectError::Unreachable => BackupError::ServerUnreachable,
        ConnectError::ProtocolMismatch { .. }
        | ConnectError::Unauthorized
        | ConnectError::InvalidConfig { .. }
        | ConnectError::TrustStoreUninitialized => {
            warn!(%error, "the server check failed in a way the host cannot fix");
            BackupError::ServerUnreachable
        }
    }
}

#[cfg(test)]
mod tests;
