//! The replication tunnel (AZ-4518, ADR-019 D8, decision D25): a WebSocket on the public listener that only an enrolled
//! data server's token opens, carrying the bytes of one PostgreSQL replication connection to the API's own database and
//! back. It forwards to that one address only and reads nothing it carries: PostgreSQL's TLS runs inside, end to end
//! between the database and the standby. The database admits replication only from the API's address and only for the
//! data servers' own logins (`deploy/postgres/pg_hba.conf`).
//!
//! Each socket is one database connection; the tunnel keeps no state. It ends both sides as soon as either one ends: a
//! revoke refuses the token from its commit on and then ends the login's database connections, which closes the tunnel
//! (D25); a restart of the database or of the data server ends it too, and the standby reconnects (AC-5).

use std::error::Error;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::{IntoResponse, Response};
use sc_observability::{log_info, log_warn};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use uuid::Uuid;

use super::hub::{Caller, Hub};

/// The largest frame a data server may send. Its side of a replication connection carries small messages only (start,
/// standby status, the base backup request); the large stream goes the other way.
const MAX_FRAME: usize = 1024 * 1024;
/// How long one frame may wait for a data server that stopped reading. While a send waits the tunnel does not see the
/// database end its side, so this bounds how long a revoked tunnel can outlive its database connection (AC-9, D25).
const SEND_LIMIT: Duration = Duration::from_secs(5);
/// What one read from the database may put into one frame.
const READ_CHUNK: usize = 64 * 1024;

pub(super) async fn tunnel(
    State(hub): State<Arc<Hub>>,
    caller: Caller,
    upgrade: WebSocketUpgrade,
) -> Response {
    let database = match hub.ports(caller.request_id) {
        Ok(ports) => ports.database_address.clone(),
        Err(problem) => return problem.into_response(),
    };
    let data_server_id = caller.data_server_id;
    upgrade
        .max_message_size(MAX_FRAME)
        .max_frame_size(MAX_FRAME)
        .on_upgrade(move |socket| run(socket, database, data_server_id))
}

async fn run(mut socket: WebSocket, database: String, data_server_id: Uuid) {
    let end = match TcpStream::connect(&database).await {
        Ok(mut db) => match db.set_nodelay(true) {
            Ok(()) => bridge(&mut socket, &mut db).await,
            Err(error) => End::failed("nodelay_not_set", error),
        },
        Err(error) => End::failed("database_unreachable", error),
    };
    let ended = TunnelEnded {
        data_server_id,
        end,
    };
    if ended.end.cause.is_some() {
        log_warn!(
            "replication tunnel ended by a failure",
            err_code = ended.end.code,
            err = &ended
        );
    } else {
        log_info!(
            "replication tunnel ended",
            err_code = ended.end.code,
            err = &ended
        );
    }
}

/// How a tunnel ended: a fixed name for the log's `err_code`, and the I/O error when one ended it.
struct End {
    code: &'static str,
    cause: Option<Box<dyn Error + Send + Sync>>,
}

impl End {
    fn closed(code: &'static str) -> End {
        End { code, cause: None }
    }

    fn failed(code: &'static str, cause: impl Error + Send + Sync + 'static) -> End {
        End {
            code,
            cause: Some(Box::new(cause)),
        }
    }
}

/// The log line's `err`: which data server's tunnel ended and how (the log schema has no data server id field).
struct TunnelEnded {
    data_server_id: Uuid,
    end: End,
}

impl fmt::Display for TunnelEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "replication tunnel of data server {} ended: {}",
            self.data_server_id, self.end.code
        )
    }
}

impl fmt::Debug for TunnelEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Error for TunnelEnded {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.end
            .cause
            .as_deref()
            .map(|cause| cause as &(dyn Error + 'static))
    }
}

/// Copies binary frames to the database and what the database sends into binary frames, until one side ends.
async fn bridge(socket: &mut WebSocket, db: &mut TcpStream) -> End {
    let mut buffer = vec![0_u8; READ_CHUNK];
    loop {
        tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Binary(bytes))) => {
                    if let Err(error) = db.write_all(&bytes).await {
                        return End::failed("database_write_failed", error);
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Text(_))) => return End::closed("text_frame_refused"),
                Some(Ok(Message::Close(_))) | None => return End::closed("data_server_closed"),
                Some(Err(error)) => return End::failed("data_server_socket_failed", error),
            },
            read = db.read(&mut buffer) => match read {
                Ok(0) => return End::closed("database_closed"),
                Ok(count) => {
                    let frame = Message::Binary(Bytes::copy_from_slice(&buffer[..count]));
                    match timeout(SEND_LIMIT, socket.send(frame)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => return End::failed("data_server_send_failed", error),
                        Err(elapsed) => return End::failed("data_server_stopped_reading", elapsed),
                    }
                }
                Err(error) => return End::failed("database_read_failed", error),
            },
        }
    }
}
