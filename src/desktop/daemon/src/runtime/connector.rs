use std::sync::Arc;

use sc_config::{ClientSettings, ConfigSources, load};
use sync_core::{ConnectError, CredentialProvider, HttpSyncClient, SyncConfig};

use crate::control::Connect;

const URL_VARIABLE: &str = "SUNNYCLOUD_SYNC_SERVER_URL";

/// Connects to the real server. The address comes from the user; everything else is configuration.
pub struct HttpConnector {
    pub sources: ConfigSources,
    pub credentials: Arc<dyn CredentialProvider>,
}

impl HttpConnector {
    fn config(&self, url: &str) -> Result<SyncConfig, ConnectError> {
        let mut sources = self.sources.clone();
        sources.env.insert(URL_VARIABLE.to_owned(), url.to_owned());
        let settings = load::<ClientSettings>(&sources);
        let config = settings.and_then(|settings| SyncConfig::from_settings(&settings));
        config.map_err(|error| {
            tracing::error!(%error, "the configuration cannot be used");
            ConnectError::InvalidConfig {
                field: "sync.server_url",
            }
        })
    }
}

impl Connect for HttpConnector {
    type Server = HttpSyncClient;

    async fn connect(&self, url: &str) -> Result<Arc<HttpSyncClient>, ConnectError> {
        let credentials = Arc::clone(&self.credentials);
        let (client, _) = HttpSyncClient::connect(self.config(url)?, credentials).await?;
        Ok(Arc::new(client))
    }
}
