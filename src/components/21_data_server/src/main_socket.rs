//! One WebSocket from this machine to the main server, opened with its own token: the replication tunnel of a data server
//! (AZ-4518) and the reading connection of a lent computer (AZ-4748). HTTPS as 01's outbound client; plain HTTP is taken
//! for a loopback host only.

use std::io;
use std::sync::Arc;

use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{InvalidDnsNameError, ServerName};
use rustls_platform_verifier::Verifier;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::InvalidHeaderValue;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, Uri, header};
use tokio_tungstenite::{WebSocketStream, client_async};

/// The address setting cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum TunnelAddressError {
    #[error("the main server address is not an http(s) address with a host")]
    Invalid,
    #[error("plain http is taken for a loopback host only")]
    PlainHttp,
    #[error("no TLS trust store on this machine")]
    NoTrust(#[source] rustls::Error),
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum SocketFailure {
    #[error("the main server is not reached")]
    Unreachable(#[source] io::Error),
    #[error("no TLS with the main server")]
    Tls(#[source] io::Error),
    #[error("the address has no usable host name")]
    Name(#[from] InvalidDnsNameError),
    #[error("the token cannot be sent")]
    Token(#[from] InvalidHeaderValue),
    /// The main server answered with this status instead of the upgrade.
    #[error("the main server refused with {0}")]
    Refused(StatusCode),
    #[error("the upgrade failed")]
    Upgrade(#[source] Box<tungstenite::Error>),
}

impl SocketFailure {
    /// A fixed name for a log line's `err_code`.
    pub fn code(&self) -> &'static str {
        match self {
            SocketFailure::Unreachable(_) => "main_server_unreachable",
            SocketFailure::Tls(_) => "main_server_tls_failed",
            SocketFailure::Name(_) | SocketFailure::Token(_) => "tunnel_request_invalid",
            SocketFailure::Refused(_) | SocketFailure::Upgrade(_) => "tunnel_upgrade_failed",
        }
    }
}

pub(crate) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

pub(crate) type OpenSocket = WebSocketStream<Box<dyn Io>>;

pub(crate) struct MainSocket {
    host: String,
    port: u16,
    /// `None` for plain HTTP to a loopback host.
    tls: Option<TlsConnector>,
    url: String,
}

impl MainSocket {
    /// `main_address` is the main server's web address, e.g. `https://drive.example.com`. Building opens no socket.
    pub fn new(main_address: &str, path: &str) -> Result<Self, TunnelAddressError> {
        let uri: Uri = main_address
            .parse()
            .map_err(|_| TunnelAddressError::Invalid)?;
        let host = uri.host().ok_or(TunnelAddressError::Invalid)?.to_owned();
        let (secure, default_port) = match uri.scheme_str() {
            Some("https") => (true, 443),
            Some("http") => (false, 80),
            _ => return Err(TunnelAddressError::Invalid),
        };
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        let loopback = bare == "localhost"
            || bare
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback());
        if !secure && !loopback {
            return Err(TunnelAddressError::PlainHttp);
        }
        let port = uri.port_u16().unwrap_or(default_port);
        let tls = if secure { Some(tls_connector()?) } else { None };
        let scheme = if secure { "wss" } else { "ws" };
        Ok(MainSocket {
            url: format!("{scheme}://{host}:{port}{path}"),
            host: bare.to_owned(),
            port,
            tls,
        })
    }

    pub async fn open(&self, token: &str) -> Result<OpenSocket, SocketFailure> {
        let upgrade = |error| SocketFailure::Upgrade(Box::new(error));
        let mut request = self.url.as_str().into_client_request().map_err(upgrade)?;
        let bearer = HeaderValue::from_str(&format!("Bearer {token}"))?;
        request.headers_mut().insert(header::AUTHORIZATION, bearer);
        match client_async(request, self.connect().await?).await {
            Ok((socket, _)) => Ok(socket),
            Err(tungstenite::Error::Http(response)) => {
                Err(SocketFailure::Refused(response.status()))
            }
            Err(error) => Err(upgrade(error)),
        }
    }

    async fn connect(&self) -> Result<Box<dyn Io>, SocketFailure> {
        let tcp = TcpStream::connect((self.host.as_str(), self.port))
            .await
            .map_err(SocketFailure::Unreachable)?;
        tcp.set_nodelay(true).map_err(SocketFailure::Unreachable)?;
        let Some(tls) = &self.tls else {
            return Ok(Box::new(tcp));
        };
        let name = ServerName::try_from(self.host.clone())?;
        let stream = tls.connect(name, tcp).await.map_err(SocketFailure::Tls)?;
        Ok(Box::new(stream))
    }
}

/// rustls with the aws-lc-rs provider and the platform's trust store, as 01's outbound client.
fn tls_connector() -> Result<TlsConnector, TunnelAddressError> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = Verifier::new(Arc::clone(&provider)).map_err(TunnelAddressError::NoTrust)?;
    // `dangerous()` is rustls's name for installing any verifier; this one is the platform verifier.
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(TunnelAddressError::NoTrust)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsConnector::from(Arc::new(config)))
}
