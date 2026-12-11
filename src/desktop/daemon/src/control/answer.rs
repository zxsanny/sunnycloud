//! What the caller is told when something fails.

use std::fmt::Display;
use std::future::Future;
use std::time::Duration;

use ipc_schema::{ControlError, ControlResult};
use sc_clock::Clock;
use sync_core::{ConnectError, SyncError};
use uuid::Uuid;

use super::NoServer;
use crate::auth::{LoginError, Session};
use crate::delete_guard::GuardError;

/// The window gives up after 5 s.
const SERVER_LIMIT: Duration = Duration::from_secs(4);

/// What has no answer of its own. The log says more under the id.
pub(super) fn internal(error: &dyn Display) -> ControlError {
    let correlation_id = Uuid::new_v4().to_string();
    tracing::error!(%correlation_id, %error, "a call of the settings window or the tray failed");
    ControlError::Internal { correlation_id }
}

/// Runs the calls of one method to the server. They are given up when the answer would come too late.
pub(super) async fn in_time<T>(
    clock: &dyn Clock,
    calls: impl Future<Output = ControlResult<T>>,
) -> ControlResult<T> {
    let now = clock.monotonic();
    let end = now.checked_add(SERVER_LIMIT).unwrap_or(now);
    tokio::select! {
        biased;
        answer = calls => answer,
        _ = clock.sleep_until_monotonic(end) => Err(ControlError::ServerUnreachable),
    }
}

/// Runs work with files or the index on a thread of its own.
pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ControlResult<T> + Send + 'static,
) -> ControlResult<T> {
    let done = tokio::task::spawn_blocking(work).await;
    done.unwrap_or_else(|error| Err(internal(&error)))
}

pub(super) fn connect_error(url: &str, error: &ConnectError) -> ControlError {
    let is_https = url
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"));
    match error {
        ConnectError::InsecureScheme => ControlError::HttpsRequired,
        ConnectError::InvalidConfig { .. } if !is_https => ControlError::HttpsRequired,
        ConnectError::UpgradeRequired { message, .. } => ControlError::UpgradeRequired {
            message: message.clone(),
        },
        other => {
            tracing::warn!(error = %other, "no usable server at the address");
            ControlError::ServerUnreachable
        }
    }
}

pub(super) fn no_server(url: Option<&str>, error: &NoServer) -> ControlError {
    match error {
        NoServer::NotSet => ControlError::ServerNotSet,
        NoServer::Connect(error) => connect_error(url.unwrap_or_default(), error),
    }
}

/// A refused token also signs the user out.
pub(super) fn sync_error(session: &Session, error: &SyncError) -> ControlError {
    session.note_sync_error(error);
    match error {
        SyncError::Transport(_) | SyncError::RateLimited { .. } | SyncError::Cancelled => {
            ControlError::ServerUnreachable
        }
        SyncError::Unauthorized => ControlError::NotSignedIn,
        SyncError::UpgradeRequired { message, .. } => ControlError::UpgradeRequired {
            message: message.clone(),
        },
        SyncError::NotFound
        | SyncError::NotAFolder
        | SyncError::InvalidName
        | SyncError::NameConflict
        | SyncError::ParentNotFound
        | SyncError::ParentGone => ControlError::UnknownFolder,
        other => internal(other),
    }
}

pub(super) fn guard_error(error: &GuardError) -> ControlError {
    match error {
        GuardError::UnknownPair => ControlError::UnknownPair,
        GuardError::NoSuchHold | GuardError::RootHold | GuardError::Paused => {
            ControlError::NoSuchHold
        }
        other => internal(other),
    }
}

pub(super) fn login_error(session: &Session, error: &LoginError) -> ControlError {
    match error {
        LoginError::ServerNotSet => ControlError::ServerNotSet,
        LoginError::HttpsRequired => ControlError::HttpsRequired,
        LoginError::InvalidServerUrl | LoginError::ServerUnreachable => {
            ControlError::ServerUnreachable
        }
        LoginError::Server(error) => sync_error(session, error),
        other => internal(other),
    }
}
