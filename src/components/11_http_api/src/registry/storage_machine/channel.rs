//! The reading connection (AZ-4748): a WebSocket a lent computer opens with its token. 11 moves frames between the socket
//! and the port and keeps the line alive; what a frame means is the port's.

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use contracts::{LentChannel, MAX_READING_FRAME};
use sc_observability::log_info;
use tokio::time::{Instant, interval_at, timeout};

use super::machine::Any;
use crate::registry::request::Services;

const PING_EVERY: Duration = Duration::from_secs(30);
/// How long one frame may wait for a computer that stopped reading.
const SEND_LIMIT: Duration = Duration::from_secs(10);

pub(super) async fn reading_channel(
    State(services): State<Services>,
    caller: Any,
    upgrade: WebSocketUpgrade,
) -> Response {
    let channels = services.storage_machines.channels.clone();
    let machine_id = caller.machine.id;
    upgrade
        .max_message_size(MAX_READING_FRAME)
        .max_frame_size(MAX_READING_FRAME)
        .on_upgrade(async move |socket| {
            let why = run(socket, channels.open(machine_id)).await;
            log_info!(
                "reading connection of a lent computer ended",
                err_code = why
            );
        })
}

/// Runs until either side ends the connection; says why it did.
async fn run(mut socket: WebSocket, mut channel: Box<dyn LentChannel>) -> &'static str {
    let mut ping = interval_at(Instant::now() + PING_EVERY, PING_EVERY);
    let mut heard = true;
    loop {
        let message = tokio::select! {
            message = socket.recv() => {
                heard = true;
                match message {
                    Some(Ok(Message::Binary(frame))) => match channel.received(frame) {
                        Ok(()) => continue,
                        Err(_) => return "foreign_frame",
                    },
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Text(_))) => return "text_frame",
                    Some(Ok(Message::Close(_))) | None => return "computer_closed",
                    Some(Err(_)) => return "receive_failed",
                }
            }
            frame = channel.next() => match frame {
                Some(frame) => Message::Binary(frame),
                None => return "ended_here",
            },
            _ = ping.tick() => {
                if !std::mem::take(&mut heard) {
                    return "computer_silent";
                }
                Message::Ping(Bytes::new())
            }
        };
        match timeout(SEND_LIMIT, socket.send(message)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return "send_failed",
            Err(_) => return "computer_stopped_reading",
        }
    }
}
