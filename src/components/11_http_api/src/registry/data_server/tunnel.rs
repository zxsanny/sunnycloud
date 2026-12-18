//! The replication tunnel (AZ-4518): a WebSocket that the data server opens; the API connects it to its own
//! database, forwarding bytes both ways. The data server's standby (pg_basebackup, then streaming replication)
//! connects to a local listener on the data server side; this route is the other end.

use std::sync::Arc;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::{IntoResponse, Response};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::hub::{Caller, Hub};

pub(super) async fn replication(
    State(hub): State<Arc<Hub>>,
    caller: Caller,
    upgrade: WebSocketUpgrade,
) -> Response {
    let db_host = match hub.ports(caller.request_id) {
        Ok(ports) => ports.replication_db_addr.clone(),
        Err(problem) => return problem.into_response(),
    };

    upgrade
        .max_message_size(4 * 1024 * 1024)
        .max_frame_size(4 * 1024 * 1024)
        .on_upgrade(move |socket| forward(socket, db_host))
}

async fn forward(mut ws: WebSocket, db_host: String) {
    let stream = match TcpStream::connect(&db_host).await {
        Ok(s) => s,
        Err(_) => {
            let _ = ws.send(Message::Close(None)).await;
            return;
        }
    };
    let (mut db_rd, mut db_wr) = stream.into_split();

    // A channel carries database bytes to the WebSocket sender. The WebSocket owner alternates between
    // sending channel items and receiving client frames.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(16);

    let db_reader = tokio::spawn(async move {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match db_rd.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    // The main loop owns the WebSocket. It reads from the channel (database → client) and from the
    // WebSocket (client → database), one at a time, whichever is ready first.
    loop {
        tokio::select! {
            biased;
            msg = ws.recv() => {
                match msg {
                    Some(Ok(Message::Binary(data))) => {
                        if db_wr.write_all(&data).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
            chunk = rx.recv() => {
                match chunk {
                    Some(data) => {
                        if ws.send(Message::Binary(data.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
        }
    }

    let _ = db_wr.shutdown().await;
    let _ = ws.send(Message::Close(None)).await;
    db_reader.abort();
}
