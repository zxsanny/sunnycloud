use std::net::SocketAddr;
use std::time::Duration;

use crate::auth::CredentialFormat;
use crate::error::HttpServerError;
use crate::server_info::ServerInfo;

/// The largest flow-control window HTTP/2 allows (RFC 9113 section 6.9.1).
const MAX_H2_WINDOW: u32 = 0x7fff_ffff;

/// The largest worker output body per derived kind (config keys `derived_max_thumb`, `derived_max_preview`,
/// `derived_max_transcode`, owned by 08), in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerOutputLimits {
    pub thumb: u64,
    pub preview: u64,
    pub transcode: u64,
}

/// The typed section 12 binds through `sc_config` (keys of helper 01; defaults live in its table).
#[derive(Debug, Clone)]
pub struct HttpConfig {
    pub public_url: String,
    /// CIDR ranges as written in the key; parsed by the layer that uses them.
    pub trusted_proxies: Vec<String>,
    /// Not in the key table yet (contract open point 1).
    pub public_addr: SocketAddr,
    pub internal_addr: SocketAddr,
    pub ops_addr: SocketAddr,
    /// The `:9091` listener of `POST /test/clock`; exists only in builds with feature `test-clock`.
    #[cfg(feature = "test-clock")]
    pub test_clock_addr: SocketAddr,
    pub max_connections: usize,
    /// Writes under way per person (`write_cap`); one more is 503 `overloaded`.
    pub max_writes_per_account: usize,
    pub h1_header_timeout: Duration,
    pub h2_stream_window: u32,
    pub h2_conn_window: u32,
    pub h2_max_streams: u32,
    pub h2_max_pending_reset: usize,
    pub h2_max_header_list: u32,
    pub h2_keepalive_interval: Duration,
    pub h2_keepalive_timeout: Duration,
    pub request_timeout: Duration,
    pub body_idle_timeout: Duration,
    /// How long a response write may make no progress before the connection is closed.
    pub download_write_idle: Duration,
    /// The ceiling of a `WorkerOutput` body, by the `{kind}` of the route.
    pub worker_output_limits: WorkerOutputLimits,
    pub shutdown_grace: Duration,
    /// One semver for every client family, or `family=semver,...`; unset means no minimum.
    pub min_client_version: Option<String>,
    /// Where an old client is sent (the `update_url` of a 426; config key `update_url`). An http(s) URL, required
    /// with `min_client_version`.
    pub update_url: Option<String>,
    /// The value `GET /api/v1/server-info` serves; its `min_client_version` must equal the one above.
    pub server_info: ServerInfo,
    /// Not in the key table yet: the session cookie name and the device token marker are not fixed by the documents.
    pub credentials: CredentialFormat,
}

impl HttpConfig {
    /// Refuses a value the accept loop cannot apply; ranges and defaults are `sc_config`'s.
    pub(crate) fn check(&self) -> Result<(), HttpServerError> {
        let invalid = |reason: &str| Err(HttpServerError::InvalidConfig(reason.to_owned()));
        if self.max_connections == 0 {
            return invalid("max_connections must be at least 1");
        }
        if self.max_writes_per_account == 0 {
            return invalid("max_writes_per_account must be at least 1");
        }
        if self.h2_max_streams == 0 {
            return invalid("h2_max_streams must be at least 1");
        }
        if self.h2_stream_window > MAX_H2_WINDOW || self.h2_conn_window > MAX_H2_WINDOW {
            return invalid("h2 windows cannot exceed 2147483647 bytes");
        }
        if self.h1_header_timeout.is_zero() {
            return invalid("h1_header_timeout must be above zero");
        }
        if self.h2_keepalive_interval.is_zero() || self.h2_keepalive_timeout.is_zero() {
            return invalid("h2 keepalive interval and timeout must be above zero");
        }
        if self.request_timeout.is_zero()
            || self.body_idle_timeout.is_zero()
            || self.download_write_idle.is_zero()
        {
            return invalid(
                "request_timeout, body_idle_timeout and download_write_idle must be above zero",
            );
        }
        self.credentials.check()
    }
}
