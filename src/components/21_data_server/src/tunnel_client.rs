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
use sc_observability::{log_info, log_warn};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::DataServerCredentials;
use crate::main_socket::{MainSocket, OpenSocket, SocketFailure, TunnelAddressError};

/// The main server's tunnel route (11's `REPLICATION_TUNNEL`).
const TUNNEL_PATH: &str = "/api/v1/data-server/replication-tunnel";
/// The main server takes frames up to 1 MiB from a data server; the standby's side is small messages.
const READ_CHUNK: usize = 64 * 1024;
/// Opening the socket, TLS and the upgrade together.
const OPEN_LIMIT: Duration = Duration::from_secs(15);
/// A send the main server does not take within this ends the tunnel, as on the main server's side.
const SEND_LIMIT: Duration = Duration::from_secs(5);

pub struct ReplicationTunnelClient {
    main: MainSocket,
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
        Ok(ReplicationTunnelClient {
            main: MainSocket::new(main_address, TUNNEL_PATH)?,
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
    async fn open(&self) -> Result<OpenSocket, End> {
        let tokens = match self.credentials.enrolment().await {
            Ok(Some((_, tokens))) => tokens,
            Ok(None) => return Err(End::closed("not_enrolled")),
            Err(error) => return Err(End::failed("credentials_not_read", error)),
        };
        let mut refused = End::closed("not_enrolled");
        for token in tokens {
            match self.main.open(token.expose()).await {
                Ok(socket) => return Ok(socket),
                Err(SocketFailure::Refused(StatusCode::UNAUTHORIZED)) => {
                    refused = End::closed("token_refused");
                }
                Err(error) => return Err(End::failed(error.code(), error)),
            }
        }
        Err(refused)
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

async fn bridge(socket: &mut OpenSocket, local: &mut TcpStream) -> End {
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
