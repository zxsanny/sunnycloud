//! The real-server suite's side of the stack (AZ-3971): where the stack is, the e2e-ctl client, accounts made
//! through the product's own sign-in, the clients the cases run, the suite's fault proxy, the data sets and
//! the report of each case.
//!
//! The cases run inside a container on the stack's `client-net` and `ctl-net` (tests/tools/sync-core-suite.sh),
//! as the consumer does: `sunnycloud.test` and `idp.test` resolve there, Caddy's internal CA root is mounted,
//! and e2e-ctl listens on the ctl-net gateway. Nothing here talks to the database or the api container directly.

mod account;
mod case;
mod ctl;
mod data;
mod proxy;

pub use account::{Account, DeviceToken, SentinelToken, fresh_account};
pub use case::{ACCESS_SENTINEL, Case, REFRESH_SENTINEL};
pub use ctl::Ctl;
pub use data::{
    AckClock, BLOCK, DiskFile, NullProgress, SeededSource, ds09, ds09_prepare, hashed_seeded,
    rss_bytes, seeded_bytes,
};
pub use proxy::{Entry, Match, Proxy, Rule};

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use rustls::{ClientConfig, RootCertStore};
use sync_core::{CredentialProvider, HttpSyncClient, SyncConfig};

/// The client version the suite connects with; the server's `min_client_version` must not be above it.
pub const CLIENT_VERSION: &str = "1.0.0";

/// Where the stack is, as tests/tools/sync-core-suite.sh passes it.
pub struct StackEnv {
    /// `https://sunnycloud.test`, Caddy on client-net.
    pub base_url: String,
    /// `http://idp.test:9000`, the mock identity provider.
    pub idp_url: String,
    pub ctl_url: String,
    pub ctl_token: String,
    /// Caddy's internal CA root, exported by tests/run.sh.
    pub root_ca: CertificateDer<'static>,
    /// `e2e-results/`, mounted read-write.
    pub results: PathBuf,
}

fn required(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| {
        panic!("harness misconfigured: {name} is not set; run the suite with tests/tools/sync-core-suite.sh")
    })
}

impl StackEnv {
    pub fn load() -> Self {
        let token_file = required("E2E_CTL_TOKEN_FILE");
        let ctl_token = std::fs::read_to_string(&token_file)
            .unwrap_or_else(|error| panic!("ctl token {token_file}: {error}"))
            .trim()
            .to_owned();
        let ca_file = required("E2E_ROOT_CA");
        let root_ca = CertificateDer::from_pem_file(&ca_file)
            .unwrap_or_else(|error| panic!("root certificate {ca_file}: {error}"));
        Self {
            base_url: required("E2E_BASE_URL").trim_end_matches('/').to_owned(),
            idp_url: required("E2E_IDP_URL").trim_end_matches('/').to_owned(),
            ctl_url: required("E2E_CTL_URL").trim_end_matches('/').to_owned(),
            ctl_token,
            root_ca,
            results: PathBuf::from(required("E2E_RESULTS_DIR")),
        }
    }

    /// `e2e-results/sync-core/`: the suite's report, logs and measurements.
    pub fn suite_dir(&self) -> PathBuf {
        self.results.join("sync-core")
    }
}

/// TLS 1.3 to Caddy, trusting only its internal CA; `alpn` as the caller needs.
pub fn edge_tls(ca: &CertificateDer<'static>, alpn: &[&[u8]]) -> ClientConfig {
    let mut roots = RootCertStore::empty();
    roots.add(ca.clone()).expect("Caddy's root is a valid CA");
    let mut config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("TLS 1.3 is supported")
            .with_root_certificates(roots)
            .with_no_client_auth();
    config.alpn_protocols = alpn.iter().map(|protocol| protocol.to_vec()).collect();
    config
}

/// The `sync` settings of the suite: product start values, except a short backoff and full hashing speed.
pub fn suite_config(url: &str) -> SyncConfig {
    SyncConfig {
        server_url: url.to_owned(),
        client_family: "desktop".to_owned(),
        client_version: CLIENT_VERSION.to_owned(),
        retry_base: Duration::from_millis(200),
        retry_max: Duration::from_secs(2),
        max_attempts_per_block: 8,
        connect_timeout: Duration::from_secs(10),
        request_idle_timeout: Duration::from_secs(60),
        longpoll_wait: Duration::from_secs(30),
        longpoll_client_margin: Duration::from_secs(10),
        h2_stream_window: 8 * 1024 * 1024,
        h2_conn_window: 32 * 1024 * 1024,
        keepalive_interval: Duration::from_secs(20),
        hash_cpu_share: 100,
        hash_checkpoint_blocks: 32,
        batch_max_bytes_in_flight: 64 * 1024 * 1024,
    }
}

/// A client straight to Caddy, as a desktop daemon connects.
pub async fn direct(env: &StackEnv, credentials: Arc<dyn CredentialProvider>) -> HttpSyncClient {
    HttpSyncClient::connect_with_roots(
        suite_config(&env.base_url),
        credentials,
        vec![env.root_ca.clone()],
    )
    .await
    .unwrap_or_else(|error| panic!("connect to {}: {error}", env.base_url))
    .0
}

/// A client whose every request goes through `proxy` (and on to Caddy).
pub async fn via(proxy: &Proxy, credentials: Arc<dyn CredentialProvider>) -> HttpSyncClient {
    HttpSyncClient::connect_with_roots(suite_config(&proxy.url()), credentials, vec![proxy.ca()])
        .await
        .unwrap_or_else(|error| panic!("connect through the proxy: {error}"))
        .0
}

/// Polls `check` every 10 ms until it holds; panics after `limit`.
pub async fn eventually(limit: Duration, what: &str, mut check: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + limit;
    while !check() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out after {limit:?} waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
