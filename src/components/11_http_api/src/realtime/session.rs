//! One open socket: `Hello`, then a single task that reads the client, keeps the connection alive and pushes the
//! feed (`realtime.md`, Connection lifecycle). No per-connection queue: the task sends inline, so a client that
//! stops reading stops its own task, and each send has a timeout.

use std::convert::Infallible;
use std::future::{Future, pending};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use contracts::{
    ChangeFeedError, ChangePage, Cursor, DriveImportNotifier, Principal, ThumbEvent, ThumbNotifier,
    ThumbSubscription, ThumbWake,
};
use sc_error::CorrelationId;
use sc_observability::{log_debug, log_error, log_warn};
use tokio::time::{Instant, interval_at, sleep_until, timeout};
use uuid::Uuid;

use super::RealtimeLimits;
use super::changes::{change_frames, thumb_number};
use super::data_servers::{self, Watch};
use super::drive_frames::{drive_import_frame, next_drive_import};
use super::frames::{
    ClientFrame, FrameError, ResetReason, decode_client, encode_hello, encode_pong, encode_reset,
    encode_shared_thumb, encode_thumb_state,
};
use super::lent_frames::Whose;
use super::shared::{self, OpenFolder};
use super::storage_machines;
use crate::account_cap::AccountPermit;
use crate::services::{ApiServices, DataServerServices};

/// The longest a held read waits; the feed clamps it to `longpoll_wait_max`.
const READ_WAIT: Duration = Duration::from_secs(55);
/// How long each step of the close handshake may take before the socket is dropped.
const CLOSE_WAIT: Duration = Duration::from_secs(1);

pub(super) struct Connection {
    pub services: Arc<ApiServices>,
    pub principal: Principal,
    pub request_id: CorrelationId,
    pub limits: RealtimeLimits,
    /// The preview events of the process; `None` where nothing announces them (no `ThumbState` is pushed).
    pub thumbs: Option<Arc<dyn ThumbNotifier>>,
    /// The Google Drive import's progress (AZ-4725); `None` where nothing announces it (no `DriveImport` is pushed).
    pub drive_imports: Option<Arc<dyn DriveImportNotifier>>,
    /// The data server ports; `None` refuses every `WatchDataServers`.
    pub data_servers: Option<Arc<DataServerServices>>,
    /// Held for as long as the socket is open.
    pub _permit: AccountPermit,
}

/// How a connection ends.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// The server closes with this code; the reason is a fixed word.
    Close(u16, &'static str),
    /// A send did not finish in time: the client stopped reading.
    Slow,
    /// The peer closed, or the socket failed.
    Gone,
}

type Read = Pin<Box<dyn Future<Output = Result<ChangePage, ChangeFeedError>> + Send>>;

/// What the loop knows of the client's resume point: the held read of the next page, once subscribed.
#[derive(Default)]
struct Subscription {
    read: Option<Read>,
}

pub(super) async fn run(mut socket: WebSocket, connection: Connection) {
    let Err(end) = drive(&mut socket, &connection).await;
    let account = connection.principal.account_id;
    finish(&mut socket, end).await;
    log_debug!("realtime socket closed", account_id = account);
}

/// Tells the peer why, when it is still there.
pub(crate) async fn finish(socket: &mut WebSocket, end: End) {
    match end {
        End::Close(code, reason) => send_close(socket, code, reason).await,
        End::Slow => send_close(socket, 4429, "too slow").await,
        End::Gone => {}
    }
}

/// The close handshake: the Close frame, then reading until the peer's own Close (or the end) so the socket is
/// not reset under frames still in flight; both steps are bounded by [`CLOSE_WAIT`].
async fn send_close(socket: &mut WebSocket, code: u16, reason: &'static str) {
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    match timeout(CLOSE_WAIT, socket.send(Message::Close(Some(frame)))).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return log_debug!("realtime close frame not sent", err = &error),
        Err(_) => return log_debug!("realtime close frame timed out"),
    }
    let drained = timeout(CLOSE_WAIT, async {
        while let Some(Ok(message)) = socket.recv().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
    })
    .await;
    if drained.is_err() {
        log_debug!("realtime peer did not answer the close frame");
    }
}

async fn drive(socket: &mut WebSocket, connection: &Connection) -> Result<Infallible, End> {
    let limits = &connection.limits;
    // Registered before `Hello`: a preview that lands after the client sees `Hello` is pushed, never missed.
    let mut thumbs = connection
        .thumbs
        .as_ref()
        .map(|notifier| notifier.subscribe());
    let mut imports = connection
        .drive_imports
        .as_ref()
        .map(|notifier| notifier.subscribe());
    let hello = encode_hello(limits.ping_interval_secs(), limits.max_client_frame_bytes())
        .map_err(|error| internal("hello did not pack", &error))?;
    send_binary(socket, hello, limits.send_timeout).await?;
    let started = Instant::now();
    let mut last_inbound = started;
    let mut keepalive = interval_at(started + limits.ping_interval, limits.ping_interval);
    let mut subscription = Subscription::default();
    let mut subscribed = false;
    let mut folder: Option<OpenFolder> = None;
    let mut watch: Option<Watch> = None;
    let mut lent: Option<storage_machines::Watch> = None;
    loop {
        let deadline = if subscribed {
            last_inbound + limits.idle_timeout
        } else {
            started + limits.subscribe_timeout
        };
        tokio::select! {
            biased;
            () = connection.services.feed_shutdown.cancelled() => {
                return Err(End::Close(1001, "going away"));
            }
            () = sleep_until(deadline) => return Err(End::Close(4408, "idle")),
            message = socket.recv() => {
                last_inbound = Instant::now();
                let message = match message {
                    Some(Ok(message)) => message,
                    Some(Err(error)) => return Err(on_socket_error(&error)),
                    None => return Err(End::Gone),
                };
                match inbound(socket, connection, message).await? {
                    Ask::Nothing => {}
                    Ask::Subscribe(cursor) => {
                        subscribed = true;
                        subscription.read = Some(arm(connection, cursor));
                    }
                    // One folder per socket: the next one replaces it.
                    Ask::Open { share_id, folder_id } => {
                        folder = shared::open(socket, connection, share_id, folder_id).await?;
                    }
                    Ask::Close { folder_id } => {
                        folder = folder.filter(|open| open.ids().1 != folder_id);
                    }
                    Ask::Watch(true) => {
                        watch = data_servers::start(socket, connection, watch.take()).await?;
                    }
                    Ask::Watch(false) => watch = None,
                    Ask::WatchLent(Some(whose)) => {
                        lent = storage_machines::start(socket, connection, whose, lent.take()).await?;
                    }
                    Ask::WatchLent(None) => lent = None,
                }
            }
            _ = keepalive.tick() => {
                send_message(socket, Message::Ping(Bytes::new()), limits.send_timeout).await?;
            }
            wake = next_thumb(&mut thumbs) => match wake {
                ThumbWake::Event(event) => {
                    let frame = thumb_frame(connection, folder.as_ref(), &event)?;
                    if let Some(frame) = frame {
                        send_binary(socket, frame, limits.send_timeout).await?;
                    }
                }
                // The own subscription is over until the client subscribes again; an open folder starts anew.
                ThumbWake::Lagged => {
                    reset(socket, connection, ResetReason::Lagged).await?;
                    subscription.read = None;
                    if let Some((share_id, folder_id)) = folder.take().map(|open| open.ids()) {
                        folder = shared::open(socket, connection, share_id, folder_id).await?;
                    }
                }
            },
            // Each frame is the whole picture: a lag inside the subscription goes on with the newest, no `Reset`.
            progress = next_drive_import(&mut imports) => {
                let frame = drive_import_frame(connection.principal.account_id, &progress)
                    .map_err(|error| internal("drive import did not pack", &error))?;
                if let Some(frame) = frame {
                    send_binary(socket, frame, limits.send_timeout).await?;
                }
            }
            page = next_page(&mut subscription.read) => {
                subscription.read = None;
                if let Some(cursor) = deliver(socket, connection, page).await? {
                    subscription.read = Some(arm(connection, cursor));
                }
            }
            () = shared::due(&mut folder) => {
                if let Some(open) = folder.take() {
                    folder = shared::look(socket, connection, open).await?;
                }
            }
            () = data_servers::due(&mut watch) => {
                if let Some(current) = watch.take() {
                    watch = data_servers::look(socket, connection, current).await?;
                }
            }
            () = storage_machines::due(&mut lent) => {
                if let Some(current) = lent.take() {
                    lent = storage_machines::look(socket, connection, current).await?;
                }
            }
        }
    }
}

/// Resolves with the next preview event; never when nothing announces them.
async fn next_thumb(thumbs: &mut Option<Box<dyn ThumbSubscription>>) -> ThumbWake {
    match thumbs {
        Some(subscription) => subscription.next().await,
        None => pending().await,
    }
}

/// An event of this account is a `ThumbState` frame, one about a file in the open shared folder a `SharedThumb`; the
/// others are not this socket's.
fn thumb_frame(
    connection: &Connection,
    folder: Option<&OpenFolder>,
    event: &ThumbEvent,
) -> Result<Option<Vec<u8>>, End> {
    let hash = event.content_hash.into_bytes();
    let state = thumb_number(event.state);
    let frame = if event.account == connection.principal.account_id {
        encode_thumb_state(hash, state)
    } else if let Some(open) = folder.filter(|open| open.shows(event)) {
        encode_shared_thumb(open.ids().1, hash, state)
    } else {
        return Ok(None);
    };
    frame
        .map(Some)
        .map_err(|error| internal("thumb state did not pack", &error))
}

/// Resolves when the held read of the subscription does; never while there is none.
async fn next_page(read: &mut Option<Read>) -> Result<ChangePage, ChangeFeedError> {
    match read {
        Some(read) => read.await,
        None => pending().await,
    }
}

/// The held read after `cursor`: the same call, with the same cursor rules and wake, as `GET /changes`.
fn arm(connection: &Connection, cursor: Cursor) -> Read {
    let feed = Arc::clone(&connection.services.change_feed);
    let revalidator = Arc::clone(&connection.services.principal_revalidator);
    let principal = connection.principal.clone();
    Box::pin(async move {
        feed.read(
            &principal,
            revalidator.as_ref(),
            cursor,
            Some(READ_WAIT),
            None,
        )
        .await
    })
}

/// What a client message asks of the loop. A `Ping` is answered on the spot.
enum Ask {
    Nothing,
    Subscribe(Cursor),
    Open { share_id: Uuid, folder_id: Uuid },
    Close { folder_id: Uuid },
    Watch(bool),
    WatchLent(Option<Whose>),
}

async fn inbound(
    socket: &mut WebSocket,
    connection: &Connection,
    message: Message,
) -> Result<Ask, End> {
    match message {
        Message::Binary(bytes) => {
            if bytes.len() > connection.limits.max_client_frame {
                return Err(End::Close(1009, "message too big"));
            }
            match decode_client(&bytes) {
                Ok(ClientFrame::Subscribe { epoch, seq }) => {
                    match (i64::try_from(epoch), i64::try_from(seq)) {
                        (Ok(epoch), Ok(seq)) => Ok(Ask::Subscribe(Cursor { epoch, seq })),
                        _ => Err(End::Close(1002, "bad value")),
                    }
                }
                Ok(ClientFrame::Ping { nonce }) => {
                    let pong = encode_pong(nonce)
                        .map_err(|error| internal("pong did not pack", &error))?;
                    send_binary(socket, pong, connection.limits.send_timeout).await?;
                    Ok(Ask::Nothing)
                }
                Ok(ClientFrame::OpenShared {
                    share_id,
                    folder_id,
                }) => Ok(Ask::Open {
                    share_id,
                    folder_id,
                }),
                Ok(ClientFrame::CloseShared { folder_id }) => Ok(Ask::Close { folder_id }),
                Ok(ClientFrame::WatchDataServers { watch }) => Ok(Ask::Watch(watch)),
                Ok(ClientFrame::WatchStorageMachines { whose }) => Ok(Ask::WatchLent(whose)),
                Err(error) => Err(malformed(connection, &error)),
            }
        }
        Message::Text(_) => Err(End::Close(1003, "binary frames only")),
        Message::Ping(_) | Message::Pong(_) => Ok(Ask::Nothing),
        Message::Close(_) => Err(End::Gone),
    }
}

fn malformed(connection: &Connection, error: &FrameError) -> End {
    log_debug!(
        "realtime frame refused",
        account_id = connection.principal.account_id,
        request_id = connection.request_id,
        err = &Debugged(format!("{error:?}"))
    );
    End::Close(1002, error.reason())
}

/// tungstenite reports a message above the configured size as a read error without a Close frame, so the
/// server sends the 1009 itself; every other read error is a socket that is gone.
pub(crate) fn on_socket_error(error: &axum::Error) -> End {
    log_debug!("realtime socket read failed", err = error);
    if error
        .to_string()
        .starts_with("Space limit exceeded: Message too long")
    {
        End::Close(1009, "message too big")
    } else {
        End::Gone
    }
}

pub(crate) fn internal(what: &'static str, error: &dyn std::fmt::Debug) -> End {
    log_error!(
        "realtime internal failure",
        err = &Debugged(format!("{what}: {error:?}"))
    );
    End::Close(1011, "internal error")
}

/// A `Debug` text as a loggable error: packbin and the ports' own errors are not all `Display`.
#[derive(Debug)]
struct Debugged(String);

impl std::fmt::Display for Debugged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Debugged {}

/// The answer of a held read: its frames, then the cursor of the next read; or a reset, or the end.
async fn deliver(
    socket: &mut WebSocket,
    connection: &Connection,
    page: Result<ChangePage, ChangeFeedError>,
) -> Result<Option<Cursor>, End> {
    let page = match page {
        Ok(page) => page,
        Err(ChangeFeedError::ResyncRequired { reason }) => {
            reset(socket, connection, reset_reason(reason)).await?;
            return Ok(None);
        }
        Err(ChangeFeedError::Unauthenticated) => return Err(End::Close(4401, "session ended")),
        Err(ChangeFeedError::TooManyHolds { .. }) => {
            return Err(End::Close(1013, "try again later"));
        }
        Err(error @ (ChangeFeedError::BadCursor | ChangeFeedError::Unexpected(_))) => {
            return Err(internal("feed read failed", &error));
        }
    };
    let epoch = u64::try_from(page.next_cursor.epoch).map_err(|error| internal("epoch", &error))?;
    for frame in change_frames(connection, epoch, &page.items).await? {
        send_binary(socket, frame, connection.limits.send_timeout).await?;
    }
    Ok(Some(page.next_cursor))
}

const fn reset_reason(reason: contracts::ResyncReason) -> ResetReason {
    match reason {
        contracts::ResyncReason::EpochChanged => ResetReason::EpochChanged,
        contracts::ResyncReason::BelowPurgeHorizon => ResetReason::BelowPurgeHorizon,
        contracts::ResyncReason::CursorAhead => ResetReason::CursorAhead,
    }
}

/// The head of the account, so the client can reload and subscribe from it.
async fn reset(
    socket: &mut WebSocket,
    connection: &Connection,
    reason: ResetReason,
) -> Result<(), End> {
    let head = connection
        .services
        .change_feed
        .head(connection.principal.account_id)
        .await
        .map_err(|error| internal("feed head failed", &error))?;
    let epoch = u64::try_from(head.epoch).map_err(|error| internal("epoch", &error))?;
    let seq = u64::try_from(head.seq).map_err(|error| internal("seq", &error))?;
    let frame =
        encode_reset(reason, epoch, seq).map_err(|error| internal("reset did not pack", &error))?;
    send_binary(socket, frame, connection.limits.send_timeout).await
}

pub(crate) async fn send_binary(
    socket: &mut WebSocket,
    frame: Vec<u8>,
    limit: Duration,
) -> Result<(), End> {
    send_message(socket, Message::Binary(frame.into()), limit).await
}

/// A send that does not finish within `limit` ends the connection as slow; one that fails ends it as gone.
pub(crate) async fn send_message(
    socket: &mut WebSocket,
    message: Message,
    limit: Duration,
) -> Result<(), End> {
    match timeout(limit, socket.send(message)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => {
            log_debug!("realtime send failed", err = &error);
            Err(End::Gone)
        }
        Err(_) => {
            log_warn!("realtime send timed out, the client stopped reading");
            Err(End::Slow)
        }
    }
}
