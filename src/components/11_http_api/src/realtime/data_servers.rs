//! The data servers an admin page follows (`realtime.md`, Admin frames). While a socket watches, it looks at once
//! and then every `data_server_look`: the session check, then the same `DataServerEnrolment::list` the admin route
//! calls (21 applies its admin rule there), then one `DataServerRow` for each row that differs from what this socket
//! sent last. The look reads the server's own database; the client asks nothing on a timer.

use std::collections::HashMap;
use std::future::pending;

use axum::extract::ws::WebSocket;
use contracts::{Actor, DataServerView, EnrolmentError};
use sc_observability::log_warn;
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use super::admin_frames::encode_data_server_row;
use super::session::{Connection, End, internal, send_binary};

/// The rows this socket sent last, and when it looks next.
pub(super) struct Watch {
    sent: HashMap<Uuid, DataServerView>,
    look_at: Instant,
}

/// Resolves when the watching socket should look; never while it does not watch.
pub(super) async fn due(watch: &mut Option<Watch>) {
    match watch {
        Some(watch) => sleep_until(watch.look_at).await,
        None => pending().await,
    }
}

/// `WatchDataServers 1`: starts with every row, or looks at once when the socket already watches.
pub(super) async fn start(
    socket: &mut WebSocket,
    connection: &Connection,
    watch: Option<Watch>,
) -> Result<Option<Watch>, End> {
    let watch = watch.unwrap_or_else(|| Watch {
        sent: HashMap::new(),
        look_at: Instant::now(),
    });
    look(socket, connection, watch).await
}

/// Pushes the rows that changed since the last look. `None` when the caller may not watch: the watch ends without a
/// frame (the page never sends it for a non-admin) and the socket goes on.
pub(super) async fn look(
    socket: &mut WebSocket,
    connection: &Connection,
    mut watch: Watch,
) -> Result<Option<Watch>, End> {
    let next = Instant::now() + connection.limits.data_server_look;
    match read(connection).await? {
        Rows::Refused => return Ok(None),
        // A failed read skips this look: the rows stay as sent, the account feed goes on.
        Rows::Skipped => {}
        Rows::Now(rows) => {
            // One limit for the whole look, as for a shared folder.
            let until = Instant::now() + connection.limits.send_timeout;
            for row in changed(&watch.sent, rows) {
                let frame = encode_data_server_row(&row)
                    .map_err(|error| internal("data server row did not pack", &error))?;
                send_binary(socket, frame, until - Instant::now()).await?;
                watch.sent.insert(row.id, row);
            }
        }
    }
    watch.look_at = next;
    Ok(Some(watch))
}

/// What one look found.
enum Rows {
    /// The caller may not watch (or no data server port is wired).
    Refused,
    /// This look could not read them.
    Skipped,
    Now(Vec<DataServerView>),
}

/// Whether the session still stands; an ended one ends the socket. `false`: it could not be checked, skip this look.
pub(super) async fn signed_in(connection: &Connection) -> Result<bool, End> {
    let revalidator = &connection.services.principal_revalidator;
    match revalidator.revalidate(&connection.principal).await {
        Ok(true) => Ok(true),
        Ok(false) => Err(End::Close(4401, "session ended")),
        Err(error) => {
            log_warn!("realtime look skipped: session check failed", err = &error);
            Ok(false)
        }
    }
}

async fn read(connection: &Connection) -> Result<Rows, End> {
    let principal = &connection.principal;
    if !signed_in(connection).await? {
        return Ok(Rows::Skipped);
    }
    let Some(ports) = &connection.data_servers else {
        return Ok(Rows::Refused);
    };
    match ports.enrolment.list(&Actor::Admin(principal.clone())).await {
        Ok(rows) => Ok(Rows::Now(rows)),
        Err(EnrolmentError::Forbidden) => {
            log_warn!(
                "realtime data server watch refused: not an admin",
                account_id = principal.account_id
            );
            Ok(Rows::Refused)
        }
        Err(error) => {
            log_warn!(
                "realtime data server look skipped: list failed",
                err = &error
            );
            Ok(Rows::Skipped)
        }
    }
}

/// The rows that differ from what was sent, in the list's order. Rows are never removed (a revoked one stays).
fn changed(sent: &HashMap<Uuid, DataServerView>, rows: Vec<DataServerView>) -> Vec<DataServerView> {
    rows.into_iter()
        .filter(|row| sent.get(&row.id) != Some(row))
        .collect()
}

#[cfg(test)]
mod tests;
