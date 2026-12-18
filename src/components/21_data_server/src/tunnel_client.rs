//! The data server's end of the replication tunnel (AZ-4518, ADR-019 D8, decision D25): a local listener for the
//! standby; each connection it accepts becomes one WebSocket to the main server's tunnel route, opened with this data
//! server's token, and carries that one replication connection's bytes both ways. PostgreSQL's TLS runs inside, end
//! to end between the standby and the main database, so this end reads nothing it carries either.
//!
//! The client keeps no state and never reconnects: when either side ends, both end, and the standby connects again by
//! itself (AC-5). The address is the main server's web address over HTTPS, or the address setting (D8); plain HTTP is
//! taken for a loopback host only.

use std::error::Error;
use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rustls::ClientConfig;
use rustls::crypto::ring;
use rustls::pki_types::ServerName;
use rustls_platform_verifier::Verifier;
use sc_observability::{log_info, log_warn};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, Uri, header};
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{WebSocketStream, client_async};

use crate::DataServerCredentials;

/// The main server's tunnel route (11's `REPLICATION_TUNNEL`).
const TUNNEL_PATH: &str = "/api/v1/data-server/replication-tunnel";
/// The main server takes frames up to 1 MiB from a data server; the standby's side is small messages.
const READ_CHUNK: usize = 64 * 1024;
/// Opening the socket, TLS and the upgrade together.
const OPEN_LIMIT: Duration = Duration::from_secs(15);
/// A send the main server does not take within this ends the tunnel, as on the main server's side.
const SEND_LIMIT: Duration = Duration::from_secs(5);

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

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

pub struct ReplicationTunnelClient {
    host: String,
    port: u16,
    /// `None` for plain HTTP to a loopback host.
    tls: Option<TlsConnector>,
    url: String,
    credentials: Arc<DataServerCredentials>,
    /// The last tunnel failed to open.
    not_opening: AtomicBool,
}

impl ReplicationTunnelClient {
    /// `main_address` is the main server's web address or the address setting, e.g. `https://drive.example.com`.
    /// Building opens no socket.
    pub fn new(
        main_address: &str,
        credentials: Arc<DataServerCredentials>,
    ) -> Result<Self, TunnelAddressError> {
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
        Ok(ReplicationTunnelClient {
            url: format!("{scheme}://{host}:{port}{TUNNEL_PATH}"),
            host: bare.to_owned(),
            port,
            tls,
            credentials,
            not_opening: AtomicBool::new(false),
        })
    }

    /// Takes the standby's connections until accepting fails; each runs as its own task.
    /// A failure of one connection before it was accepted is logged and the listener goes on; any other accept
    /// failure is returned.
    pub async fn serve(self: Arc<Self>, listener: TcpListener) -> io::Error {
        loop {
            match listener.accept().await {
                Ok((local, _)) => {
                    let client = Arc::clone(&self);
                    tokio::spawn(async move { client.forward(local).await });
                }
                Err(error) if one_connection(&error) => log_warn!(
                    "replication tunnel connection not accepted",
                    err_code = "standby_connection_lost",
                    err = &error
                ),
                Err(error) if out_of_resources(&error) => {
                    log_warn!(
                        "replication tunnel connection not accepted",
                        err_code = "out_of_resources",
                        err = &error
                    );
                    // Accepting again at once would fail the same way in a tight loop.
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                Err(error) => return error,
            }
        }
    }

    /// Both ends are closed by dropping them when this returns.
    async fn forward(&self, mut local: TcpStream) {
        let (opened, end) = match timeout(OPEN_LIMIT, self.open()).await {
            Ok(Ok(mut socket)) => (true, bridge(&mut socket, &mut local).await),
            Ok(Err(end)) => (false, end),
            Err(elapsed) => (false, End::failed("tunnel_open_timed_out", elapsed)),
        };
        // While the main server cannot be reached the standby retries every few seconds: only the first tunnel that
        // fails to open after one that opened is a warning (the lag alarm reports the outage).
        let repeated = if opened {
            self.not_opening.store(false, Ordering::Relaxed);
            false
        } else {
            self.not_opening.swap(true, Ordering::Relaxed)
        };
        let ended = TunnelEnded(end);
        match &ended.0.cause {
            Some(_) if !repeated => log_warn!(
                "replication tunnel ended",
                err_code = ended.0.code,
                err = &ended
            ),
            _ => log_info!(
                "replication tunnel ended",
                err_code = ended.0.code,
                err = &ended
            ),
        }
    }

    /// The WebSocket, with the current token and, when the main server refuses it, the previous one (a rotation in
    /// flight, `DataServerCredentials`).
    async fn open(&self) -> Result<WebSocketStream<Box<dyn Io>>, End> {
        let tokens = match self.credentials.enrolment().await {
            Ok(Some((_, tokens))) => tokens,
            Ok(None) => return Err(End::closed("not_enrolled")),
            Err(error) => return Err(End::failed("credentials_not_read", error)),
        };
        let mut refused = End::closed("not_enrolled");
        for token in tokens {
            let mut request = self
                .url
                .as_str()
                .into_client_request()
                .map_err(|error| End::failed("tunnel_request_invalid", error))?;
            let bearer = HeaderValue::from_str(&format!("Bearer {}", token.expose()))
                .map_err(|error| End::failed("tunnel_request_invalid", error))?;
            request.headers_mut().insert(header::AUTHORIZATION, bearer);
            match client_async(request, self.connect().await?).await {
                Ok((socket, _)) => return Ok(socket),
                Err(tungstenite::Error::Http(response))
                    if response.status() == StatusCode::UNAUTHORIZED =>
                {
                    refused = End::closed("token_refused");
                }
                Err(error) => return Err(End::failed("tunnel_upgrade_failed", error)),
            }
        }
        Err(refused)
    }

    async fn connect(&self) -> Result<Box<dyn Io>, End> {
        let tcp = TcpStream::connect((self.host.as_str(), self.port))
            .await
            .map_err(|error| End::failed("main_server_unreachable", error))?;
        tcp.set_nodelay(true)
            .map_err(|error| End::failed("main_server_unreachable", error))?;
        let Some(tls) = &self.tls else {
            return Ok(Box::new(tcp));
        };
        let name = ServerName::try_from(self.host.clone())
            .map_err(|error| End::failed("tunnel_request_invalid", error))?;
        let stream = tls
            .connect(name, tcp)
            .await
            .map_err(|error| End::failed("main_server_tls_failed", error))?;
        Ok(Box::new(stream))
    }
}

/// An accept failure that concerns one connection only; the listener is still sound.
fn one_connection(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::Interrupted
    )
}

/// A short lack of file descriptors, buffers or memory (Linux ENFILE, EMFILE, ENOBUFS, ENOMEM).
fn out_of_resources(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(23 | 24 | 105 | 12))
}

/// rustls with the ring provider and the platform's trust store, as 01's outbound client.
fn tls_connector() -> Result<TlsConnector, TunnelAddressError> {
    let provider = Arc::new(ring::default_provider());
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

async fn bridge(socket: &mut WebSocketStream<Box<dyn Io>>, local: &mut TcpStream) -> End {
    let mut buffer = vec![0_u8; READ_CHUNK];
    loop {
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Binary(bytes))) => {
                    if let Err(error) = local.write_all(&bytes).await {
                        return End::failed("standby_write_failed", error);
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                Some(Ok(Message::Text(_))) => return End::closed("text_frame_refused"),
                Some(Ok(Message::Close(_))) | None => return End::closed("main_server_closed"),
                Some(Err(error)) => return End::failed("main_server_socket_failed", error),
            },
            read = local.read(&mut buffer) => match read {
                Ok(0) => return End::closed("standby_closed"),
                Ok(count) => {
                    let frame = Message::binary(buffer[..count].to_vec());
                    match timeout(SEND_LIMIT, socket.send(frame)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => return End::failed("main_server_send_failed", error),
                        Err(elapsed) => return End::failed("main_server_stopped_reading", elapsed),
                    }
                }
                Err(error) => return End::failed("standby_read_failed", error),
            },
        }
    }
}

/// How one tunnel ended: a code for the log line, and the cause when it failed.
struct End {
    code: &'static str,
    cause: Option<Box<dyn Error + Send + Sync>>,
}

impl End {
    fn closed(code: &'static str) -> Self {
        End { code, cause: None }
    }

    fn failed(code: &'static str, cause: impl Error + Send + Sync + 'static) -> Self {
        End {
            code,
            cause: Some(Box::new(cause)),
        }
    }
}

struct TunnelEnded(End);

impl fmt::Display for TunnelEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "replication tunnel ended: {}", self.0.code)
    }
}

impl fmt::Debug for TunnelEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Error for TunnelEnded {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.0
            .cause
            .as_deref()
            .map(|cause| cause as &(dyn Error + 'static))
    }
}
