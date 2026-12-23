//! One open socket: what the browser sends goes to the room, what the room tells goes to the browser.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use contracts::{LiveCaller, LiveEnd, LiveSeat, LiveTell, Principal};
use tokio::time::{Instant, interval_at, sleep_until};
use uuid::Uuid;

use super::LiveSockets;
use super::frames::{FromClient, PONG, decode, encode};
use crate::account_cap::AccountPermit;
use crate::realtime::session::{End, finish, internal, on_socket_error, send_binary, send_message};

/// How often the session itself is read again; the room does the same for the rights to the file.
const SESSION_LOOK: Duration = Duration::from_secs(5);

pub(super) struct Connection {
    pub live: Arc<LiveSockets>,
    pub caller: LiveCaller,
    pub principal: Principal,
    pub node: Uuid,
    /// Held for as long as the socket is open.
    pub _permit: AccountPermit,
}

pub(super) async fn run(mut socket: WebSocket, connection: Connection) {
    let Err(end) = drive(&mut socket, &connection).await;
    finish(&mut socket, end).await;
}

async fn drive(socket: &mut WebSocket, connection: &Connection) -> Result<Infallible, End> {
    let live = &connection.live;
    let limits = &live.limits;
    let Some(rooms) = &live.rooms else {
        return Err(closed(LiveEnd::NotFound));
    };
    let mut seat = rooms
        .enter(connection.caller.clone(), connection.node)
        .await
        .map_err(closed)?;
    let started = Instant::now();
    let mut last_inbound = started;
    let mut keepalive = interval_at(started + limits.ping_interval, limits.ping_interval);
    let mut session = interval_at(started + SESSION_LOOK, SESSION_LOOK);
    loop {
        tokio::select! {
            () = live.services.feed_shutdown.cancelled() => {
                return Err(End::Close(1001, "going away"));
            }
            () = sleep_until(last_inbound + limits.idle_timeout) => {
                return Err(End::Close(4408, "idle"));
            }
            message = socket.recv() => {
                match message {
                    Some(Ok(message)) => {
                        inbound(socket, seat.as_mut(), message, limits.send_timeout).await?;
                        // A room that saves takes the message late, and that is not the client's silence.
                        last_inbound = Instant::now();
                    }
                    Some(Err(error)) => return Err(on_socket_error(&error)),
                    None => return Err(End::Gone),
                }
            }
            tell = seat.next() => match (&tell, encode(&tell)) {
                (LiveTell::End(end), _) => return Err(closed(*end)),
                (_, Some(frame)) => send_binary(socket, frame, limits.send_timeout).await?,
                (_, None) => {}
            },
            _ = keepalive.tick() => {
                send_message(socket, Message::Ping(Vec::new().into()), limits.send_timeout).await?;
            }
            _ = session.tick() => {
                let revalidator = &live.services.principal_revalidator;
                let stands = revalidator.revalidate(&connection.principal).await;
                if !stands.map_err(|error| internal("session not read", &error))? {
                    return Err(End::Close(4401, "session ended"));
                }
            }
        }
    }
}

async fn inbound(
    socket: &mut WebSocket,
    seat: &mut dyn LiveSeat,
    message: Message,
    send_timeout: Duration,
) -> Result<(), End> {
    match message {
        Message::Binary(bytes) => match decode(&bytes) {
            Some(FromClient::Ask(ask)) => seat.ask(ask).await,
            Some(FromClient::Ping) => send_binary(socket, PONG.to_vec(), send_timeout).await?,
            None => return Err(closed(LiveEnd::Broken)),
        },
        Message::Text(_) => return Err(End::Close(1003, "binary frames only")),
        Message::Ping(_) | Message::Pong(_) => {}
        Message::Close(_) => return Err(End::Gone),
    }
    Ok(())
}

const fn closed(end: LiveEnd) -> End {
    match end {
        LiveEnd::NotFound => End::Close(4404, "not found"),
        LiveEnd::Unreadable => End::Close(4415, "cannot be opened"),
        LiveEnd::TooLarge => End::Close(4413, "too large"),
        LiveEnd::Full => End::Close(4503, "full"),
        LiveEnd::Slow => End::Slow,
        LiveEnd::Broken => End::Close(1002, "bad message"),
        LiveEnd::Failed => End::Close(1011, "internal error"),
    }
}
