//! `ConnectError`, the refusals of `HttpSyncClient::connect` (`sync_api.md` construction and negotiation).

use thiserror::Error;

/// Why `connect` gave no client. Messages are fixed strings: nothing from the server reaches `Display`.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error), uniffi(flat_error))]
pub enum ConnectError {
    /// `sync.server_url` is `http://` and the build does not have `allow-plain-http`.
    #[error("plain http is not allowed")]
    InsecureScheme,
    /// No usable answer from the server: no connection, a failed TLS 1.3 / `h2` handshake, a timeout, or a refusal to serve.
    #[error("server unreachable")]
    Unreachable,
    /// `message` is meant for the user. `update_url` is `None` when the client decided itself: `server-info` carries none.
    #[error("client upgrade required")]
    UpgradeRequired {
        message: String,
        update_url: Option<String>,
    },
    /// The server's `server-info` is outside what this client accepts; `what` names the field.
    #[error("protocol mismatch ({what})")]
    ProtocolMismatch { what: &'static str },
    #[error("unauthorized")]
    Unauthorized,
    /// A local setting the client cannot use (a malformed server URL, client family or client version).
    #[error("invalid configuration ({field})")]
    InvalidConfig { field: &'static str },
    /// Android only: the app has not initialised the system trust store in this process
    /// (`TlsTrustBridge.nativeInit`), so no TLS connection is attempted.
    #[error("trust store not initialised")]
    TrustStoreUninitialized,
}
