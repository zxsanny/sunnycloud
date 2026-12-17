//! The shared folder that a socket follows (`realtime.md`, Shared folders). At every wake of the owner's feed, and at
//! least every `shared_recheck`, the caller's session and the share are read again and then what changed in the folder.
//! 02 decides what a member may hear about; this file only packs it.

use std::future::pending;

use axum::extract::ws::WebSocket;
use contracts::{
    FeedWake, FolderWatch, FolderWatchError, NodeKind, NodeView, SharedScope, ThumbEvent,
    UserShareError,
};
use sc_ids::FileHash;
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use super::changes::thumb_number;
use super::frames::{
    EndReason, SharedItem, encode_shared_change, encode_shared_ended, encode_shared_gone,
    encode_shared_opened,
};
use super::session::{Connection, End, internal, send_binary};

pub(super) struct OpenFolder {
    share_id: Uuid,
    owner: Uuid,
    watch: FolderWatch,
    wake: Box<dyn FeedWake>,
    recheck_at: Instant,
}

impl OpenFolder {
    pub(super) fn ids(&self) -> (Uuid, Uuid) {
        (self.share_id, self.watch.folder_id)
    }

    /// Whether the event is about a preview of a file in this folder.
    pub(super) fn shows(&self, event: &ThumbEvent) -> bool {
        event.account == self.owner && self.watch.holds(event.content_hash)
    }
}

/// Resolves when something may have changed in the open folder; never while none is open.
pub(super) async fn due(open: &mut Option<OpenFolder>) {
    match open {
        Some(open) => tokio::select! {
            () = open.wake.next() => {}
            () = sleep_until(open.recheck_at) => {}
        },
        None => pending().await,
    }
}

/// Starts to follow the folder and says so, or says why not.
pub(super) async fn open(
    socket: &mut WebSocket,
    connection: &Connection,
    share_id: Uuid,
    folder_id: Uuid,
) -> Result<Option<OpenFolder>, End> {
    let Some(scope) = reopen(connection, share_id).await? else {
        return ended(socket, connection, folder_id, EndReason::ShareOver).await;
    };
    let services = &connection.services;
    // Registered before the folder is read, so a change between the two is not lost.
    let wake = services.change_feed.wake(scope.owner());
    let watch = match services.shared_tree.watch_folder(&scope, folder_id).await {
        Ok(watch) => watch,
        Err(error) => return refused(socket, connection, folder_id, error).await,
    };
    let frame = encode_shared_opened(folder_id)
        .map_err(|error| internal("shared folder did not pack", &error))?;
    send_binary(socket, frame, connection.limits.send_timeout).await?;
    Ok(Some(OpenFolder {
        share_id,
        owner: scope.owner(),
        watch,
        wake,
        recheck_at: Instant::now() + connection.limits.shared_recheck,
    }))
}

/// Pushes what changed in the folder since the last look. `None` when the socket follows it no longer.
pub(super) async fn look(
    socket: &mut WebSocket,
    connection: &Connection,
    mut open: OpenFolder,
) -> Result<Option<OpenFolder>, End> {
    let (share_id, folder_id) = open.ids();
    let Some(scope) = reopen(connection, share_id).await? else {
        return ended(socket, connection, folder_id, EndReason::ShareOver).await;
    };
    let tree = &connection.services.shared_tree;
    let changes = match tree.folder_changes(&scope, &mut open.watch).await {
        Ok(changes) => changes,
        Err(error) => return refused(socket, connection, folder_id, error).await,
    };
    // One limit for all of them: a client that reads slowly must not put off the next look at its session and share.
    let until = Instant::now() + connection.limits.send_timeout;
    for (node_id, seq) in changes.gone {
        let seq = u64::try_from(seq).map_err(|error| internal("seq", &error))?;
        let frame = encode_shared_gone(folder_id, node_id, seq)
            .map_err(|error| internal("shared removal did not pack", &error))?;
        send_binary(socket, frame, until - Instant::now()).await?;
    }
    for item in changes.here {
        let frame = encode_shared_change(&shared_item(folder_id, item)?)
            .map_err(|error| internal("shared change did not pack", &error))?;
        send_binary(socket, frame, until - Instant::now()).await?;
    }
    open.recheck_at = Instant::now();
    if !changes.more {
        open.recheck_at += connection.limits.shared_recheck;
    }
    Ok(Some(open))
}

/// The share as it is now, for a session that still stands. `None` when the share is over.
async fn reopen(connection: &Connection, share_id: Uuid) -> Result<Option<SharedScope>, End> {
    let (services, principal) = (&connection.services, &connection.principal);
    match services.principal_revalidator.revalidate(principal).await {
        Ok(true) => {}
        Ok(false) => return Err(End::Close(4401, "session ended")),
        Err(error) => return Err(internal("session check failed", &error)),
    }
    match services
        .user_shares
        .open(principal.account_id, share_id)
        .await
    {
        Ok(scope) => Ok(Some(scope)),
        Err(UserShareError::NotFound) => Ok(None),
        Err(error) => Err(internal("opening a share failed", &error)),
    }
}

async fn refused(
    socket: &mut WebSocket,
    connection: &Connection,
    folder_id: Uuid,
    error: FolderWatchError,
) -> Result<Option<OpenFolder>, End> {
    let reason = match error {
        FolderWatchError::NotFound => EndReason::FolderGone,
        FolderWatchError::TooLarge => EndReason::TooLarge,
        FolderWatchError::Unexpected(_) => return Err(internal("shared folder failed", &error)),
    };
    ended(socket, connection, folder_id, reason).await
}

async fn ended(
    socket: &mut WebSocket,
    connection: &Connection,
    folder_id: Uuid,
    reason: EndReason,
) -> Result<Option<OpenFolder>, End> {
    let frame = encode_shared_ended(folder_id, reason)
        .map_err(|error| internal("the end of a shared folder did not pack", &error))?;
    send_binary(socket, frame, connection.limits.send_timeout).await?;
    Ok(None)
}

fn shared_item(folder_id: Uuid, item: NodeView) -> Result<SharedItem, End> {
    Ok(SharedItem {
        folder_id,
        seq: u64::try_from(item.seq).map_err(|error| internal("seq", &error))?,
        node_id: item.id,
        folder: item.kind == NodeKind::Folder,
        thumb: thumb_number(item.thumb_state),
        name: item.name,
        revision_id: item.current_revision_id,
        size: item
            .size
            .map(u64::try_from)
            .transpose()
            .map_err(|error| internal("size", &error))?,
        content_hash: item.content_hash.map(FileHash::into_bytes),
        media_type: item.media_type,
    })
}
