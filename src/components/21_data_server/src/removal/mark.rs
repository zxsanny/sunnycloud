//! Marking (AC-1, AC-2, AC-5): the held copies are looked up in the replica in pages, from where the last step
//! stopped, at most `scan_budget` per step. A copy whose file the main server no longer keeps starts waiting from
//! `now` on this server's own clock, with its kind from the owners files (no line: a user file of unknown account);
//! a waiting or kept copy whose file is back stops waiting. A replica with no file record while the volume holds
//! copies is no view at all: the step holds (AC-5).

use std::collections::{BTreeMap, HashMap};

use sc_clock::Timestamp;
use uuid::Uuid;

use super::book::Entry;
use super::keeper::{Failure, Shared};
use super::owners::Kind;
use super::replica_repo;
use crate::fault;

pub(super) async fn mark(
    shared: &Shared,
    cursor: &mut Option<Uuid>,
    now: Timestamp,
    waiting: &mut BTreeMap<Uuid, Entry>,
) -> Result<(), Failure> {
    let (stored, replica) = (&shared.ports.stored, &shared.ports.replica);
    let settings = shared.settings;
    let any_record = replica_repo::any_record(replica)
        .await
        .map_err(|error| shared.replica_failure(error))?;
    if !any_record {
        let held = stored
            .held_ids(None, 1)
            .await
            .map_err(|error| shared.volume_failure("held copies not listed", error))?;
        if held.is_empty() {
            *cursor = None;
            return Ok(());
        }
        return Err(Failure::Hold(fault::event(
            "replica holds no file record while copies are held",
            Some(shared.data_server_id),
        )));
    }
    // The owners files are read once per step, and only when a copy is newly seen gone.
    let mut kinds: Option<HashMap<Uuid, Kind>> = None;
    let mut scanned = 0_u32;
    loop {
        let ask = settings.page_size.min(settings.scan_budget - scanned);
        let page = stored
            .held_ids(*cursor, ask)
            .await
            .map_err(|error| shared.volume_failure("held copies not listed", error))?;
        let present = replica_repo::present(replica, &page)
            .await
            .map_err(|error| shared.replica_failure(error))?;
        for blob_id in &page {
            if present.contains(blob_id) {
                waiting.remove(blob_id);
                continue;
            }
            if waiting.contains_key(blob_id) {
                continue;
            }
            let kinds = match &mut kinds {
                Some(kinds) => kinds,
                None => kinds.insert(
                    shared
                        .files("owners files not read", |_, owners| owners.kinds())
                        .await?,
                ),
            };
            let kind = kinds.get(blob_id).copied().unwrap_or(Kind::User);
            waiting.insert(
                *blob_id,
                Entry {
                    first_seen: now,
                    kind,
                    kept: false,
                },
            );
        }
        // `ask` is at most `u32::MAX`, so the page length fits.
        scanned += page.len() as u32;
        if (page.len() as u32) < ask {
            *cursor = None;
            return Ok(());
        }
        *cursor = page.last().copied();
        if scanned >= settings.scan_budget {
            return Ok(());
        }
    }
}
