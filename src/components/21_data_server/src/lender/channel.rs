//! The reading connection of a lent computer (AZ-4748): opened from here, so the owner's router needs no setting. The main
//! server asks for pieces of files that exist only on lent computers; anything it asks for that is not in place here is
//! answered "not held".

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use sc_ids::{RawToken, TokenKind};
use sc_observability::{log_info, log_warn};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use super::store::LentStore;
use crate::main_socket::{MainSocket, OpenSocket, TunnelAddressError};
use crate::reading::frames::{self, PART, ReadRequest};

const PATH: &str = "/api/v1/storage-machine/reading-channel";
const OPEN_LIMIT: Duration = Duration::from_secs(15);
const SEND_LIMIT: Duration = Duration::from_secs(30);
/// The main server pings every 30 s: this long without a word and it is gone.
const SILENCE: Duration = Duration::from_secs(90);
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// The main server never has more requests open; one that does is not answered further.
const REQUESTS: usize = 8;
/// Parts read from the disk and not yet sent.
const PARTS_AHEAD: usize = 4;

pub struct ReadingChannel {
    main: MainSocket,
    token: RawToken,
    store: Arc<LentStore>,
}

impl ReadingChannel {
    pub fn new(
        server: &str,
        token: String,
        store: Arc<LentStore>,
    ) -> Result<ReadingChannel, TunnelAddressError> {
        Ok(ReadingChannel {
            main: MainSocket::new(server, PATH)?,
            token: RawToken::from_presented(TokenKind::StorageMachineToken, token),
            store,
        })
    }

    /// Keeps the connection open. After a cut it is opened again at once, then after waits that double up to a minute.
    pub async fn run(&self) -> Infallible {
        let mut wait = FIRST_WAIT;
        let mut said = false;
        loop {
            match timeout(OPEN_LIMIT, self.main.open(self.token.expose())).await {
                Ok(Ok(socket)) => {
                    log_info!("reading connection open");
                    (wait, said) = (FIRST_WAIT, false);
                    let why = self.serve(socket).await;
                    log_info!("reading connection ended", err_code = why);
                    tokio::time::sleep(wait).await;
                    continue;
                }
                // The work round says why; only the first failure in a row is worth a line here.
                Ok(Err(error)) if !said => log_warn!(
                    "reading connection not opened",
                    err_code = error.code(),
                    err = &error
                ),
                Err(_) if !said => log_warn!(
                    "reading connection not opened",
                    err_code = "main_server_silent"
                ),
                Ok(Err(_)) | Err(_) => {}
            }
            said = true;
            tokio::time::sleep(wait).await;
            wait = LONGEST_WAIT.min(wait * 2);
        }
    }

    /// Answers until the connection ends; says why it did.
    async fn serve(&self, socket: OpenSocket) -> &'static str {
        let (mut sink, mut stream) = socket.split();
        let (parts, mut ready) = mpsc::channel::<Bytes>(PARTS_AHEAD);
        let slots = Arc::new(Semaphore::new(REQUESTS));
        // Dropped with this future, so no answer outlives its connection.
        let mut answers = JoinSet::new();
        let sending = async {
            while let Some(frame) = ready.recv().await {
                match timeout(SEND_LIMIT, sink.send(Message::Binary(frame))).await {
                    Ok(Ok(())) => {}
                    Ok(Err(_)) => return "send_failed",
                    Err(_) => return "main_server_stopped_reading",
                }
            }
            "stopped"
        };
        let receiving = async {
            loop {
                let request = match timeout(SILENCE, stream.next()).await {
                    Ok(Some(Ok(Message::Binary(frame)))) => ReadRequest::decode(&frame),
                    // Reading on also sends the answer to a ping.
                    Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
                    Ok(Some(Ok(Message::Close(_))) | None) => return "main_server_closed",
                    Ok(Some(Ok(_))) => None,
                    Ok(Some(Err(_))) => return "receive_failed",
                    Err(_) => return "main_server_silent",
                };
                let Some(request) = request else {
                    return "unknown_request";
                };
                let Ok(slot) = Arc::clone(&slots).try_acquire_owned() else {
                    return "too_many_requests";
                };
                while answers.try_join_next().is_some() {}
                let (store, parts) = (Arc::clone(&self.store), parts.clone());
                answers.spawn(async move {
                    answer(store, request, slot, parts).await;
                });
            }
        };
        tokio::select! {
            why = sending => why,
            why = receiving => why,
        }
    }
}

async fn answer(
    store: Arc<LentStore>,
    request: ReadRequest,
    slot: tokio::sync::OwnedSemaphorePermit,
    parts: mpsc::Sender<Bytes>,
) {
    let ReadRequest {
        id,
        blob_id,
        offset,
        len,
    } = request;
    let read =
        tokio::task::spawn_blocking(move || store.read_held(blob_id, offset, u64::from(len))).await;
    // A disk that cannot read the piece is as good as a copy that is not here: the other holder is asked.
    let Ok(Ok(Some(bytes))) = read else {
        drop(slot);
        drop(parts.send(frames::not_held(id)).await);
        return;
    };
    let mut pieces = bytes.chunks(PART).peekable();
    let mut slot = Some(slot);
    while let Some(piece) = pieces.next() {
        if pieces.peek().is_none() {
            // Free before the last part leaves: the main server asks again as soon as it has it.
            slot.take();
        }
        if parts.send(frames::part(id, piece)).await.is_err() {
            return;
        }
    }
}
