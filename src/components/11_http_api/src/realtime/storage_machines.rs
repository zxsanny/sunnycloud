//! The lent computers a page follows (`realtime.md`, AZ-4745): the Account page the person's own, the admin page all of
//! them. Like `data_servers.rs`: a look at once and then every `data_server_look`, the session check first, then the
//! port the REST route calls, which applies its own rule. A computer that is no longer listed is told as gone.

use std::collections::{HashMap, HashSet};
use std::future::pending;

use axum::extract::ws::WebSocket;
use contracts::{Actor, LendingError, StorageMachineView};
use sc_observability::log_warn;
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use super::data_servers::signed_in;
use super::lent_frames::{Whose, encode_gone, encode_row};
use super::session::{Connection, End, internal, send_binary};

pub(super) struct Watch {
    whose: Whose,
    sent: HashMap<Uuid, StorageMachineView>,
    look_at: Instant,
}

/// Resolves when the watching socket should look; never while it does not watch.
pub(super) async fn due(watch: &mut Option<Watch>) {
    match watch {
        Some(watch) => sleep_until(watch.look_at).await,
        None => pending().await,
    }
}

/// `WatchStorageMachines`: starts with every row, or looks at once when the socket already watches the same ones.
pub(super) async fn start(
    socket: &mut WebSocket,
    connection: &Connection,
    whose: Whose,
    watch: Option<Watch>,
) -> Result<Option<Watch>, End> {
    let watch = watch
        .filter(|watch| watch.whose == whose)
        .unwrap_or_else(|| Watch {
            whose,
            sent: HashMap::new(),
            look_at: Instant::now(),
        });
    look(socket, connection, watch).await
}

/// Pushes what changed since the last look. `None` when the caller may not watch: the watch ends without a frame.
pub(super) async fn look(
    socket: &mut WebSocket,
    connection: &Connection,
    mut watch: Watch,
) -> Result<Option<Watch>, End> {
    watch.look_at = Instant::now() + connection.limits.data_server_look;
    if !signed_in(connection).await? {
        return Ok(Some(watch));
    }
    let rows = match read(connection, watch.whose).await {
        Ok(rows) => rows,
        Err(LendingError::Forbidden) => return Ok(None),
        // The rows stay as sent, the account feed goes on.
        Err(error) => {
            log_warn!("realtime lent computer look skipped", err = &error);
            return Ok(Some(watch));
        }
    };
    let until = Instant::now() + connection.limits.send_timeout;
    let (changed, gone) = difference(&watch.sent, rows);
    for id in gone {
        let frame = encode_gone(id).map_err(|error| internal("lent computer", &error))?;
        send_binary(socket, frame, until - Instant::now()).await?;
        watch.sent.remove(&id);
    }
    for row in changed {
        let frame = encode_row(&row).map_err(|error| internal("lent computer", &error))?;
        send_binary(socket, frame, until - Instant::now()).await?;
        watch.sent.insert(row.id, row);
    }
    Ok(Some(watch))
}

async fn read(
    connection: &Connection,
    whose: Whose,
) -> Result<Vec<StorageMachineView>, LendingError> {
    let lending = &connection.services.storage_machines.lending;
    let principal = &connection.principal;
    match whose {
        Whose::Own => lending.own(principal).await.map(|own| own.machines),
        Whose::Everybody => lending.all(&Actor::Admin(principal.clone())).await,
    }
}

/// The rows that differ from what was sent, in the list's order, and the computers no longer listed.
fn difference(
    sent: &HashMap<Uuid, StorageMachineView>,
    rows: Vec<StorageMachineView>,
) -> (Vec<StorageMachineView>, Vec<Uuid>) {
    let listed: HashSet<Uuid> = rows.iter().map(|row| row.id).collect();
    let gone = sent
        .keys()
        .copied()
        .filter(|id| !listed.contains(id))
        .collect();
    let changed = rows
        .into_iter()
        .filter(|row| sent.get(&row.id) != Some(row))
        .collect();
    (changed, gone)
}

#[cfg(test)]
mod tests {
    use contracts::{LentTally, StorageMachineState};
    use sc_clock::Timestamp;

    use super::*;

    fn row(id: u128) -> StorageMachineView {
        StorageMachineView {
            id: Uuid::from_u128(id),
            account_id: Uuid::from_u128(100),
            name: "nas".to_owned(),
            state: StorageMachineState::Joined,
            added_at: Timestamp::from_unix_micros(1),
            joined_at: None,
            removed_at: None,
            last_contact_at: None,
            needs_new_join: false,
            space: None,
            copies: LentTally::default(),
        }
    }

    #[test]
    fn a_new_and_a_changed_computer_are_sent_and_an_unlisted_one_is_gone() {
        // Arrange
        let sent = [1, 2, 3].map(|id| (Uuid::from_u128(id), row(id))).into();
        let mut moved = row(2);
        moved.copies.proven_files = 1;

        // Act
        let (changed, gone) = difference(&sent, vec![row(1), moved.clone(), row(4)]);

        // Assert
        assert_eq!(changed, vec![moved, row(4)]);
        assert_eq!(gone, vec![Uuid::from_u128(3)]);
    }
}
