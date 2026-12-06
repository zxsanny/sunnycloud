//! Removals (AC-1, AC-2): every waiting copy (not kept) whose first-seen time plus the delay has passed on this
//! server's own clock, at most `scan_budget` per step. The due copies are looked up in the replica once more first: a
//! file that is back stops waiting and stays. An absent copy is already removed.

use std::collections::BTreeMap;

use contracts::BlobError;
use sc_clock::Timestamp;
use uuid::Uuid;

use super::book::Entry;
use super::keeper::{Failure, Shared};
use super::replica_repo;

/// Returns the copies removed.
pub(super) async fn remove_due(
    shared: &Shared,
    now: Timestamp,
    waiting: &mut BTreeMap<Uuid, Entry>,
) -> Result<u64, Failure> {
    let settings = shared.settings;
    let due: Vec<Uuid> = waiting
        .iter()
        .filter(|(_, entry)| !entry.kept)
        .filter(|(_, entry)| {
            entry
                .first_seen
                .checked_add(settings.delay)
                .is_some_and(|at| at <= now)
        })
        .map(|(blob_id, _)| *blob_id)
        .take(settings.scan_budget as usize)
        .collect();
    let mut removed = 0;
    for batch in due.chunks(settings.page_size as usize) {
        let present = replica_repo::present(&shared.ports.replica, batch)
            .await
            .map_err(|error| shared.replica_failure(error))?;
        for blob_id in batch {
            if !present.contains(blob_id) {
                match shared.ports.stored.remove_held(*blob_id).await {
                    Ok(()) => removed += 1,
                    Err(BlobError::BlobMissing) => {}
                    Err(error) => {
                        return Err(shared.volume_failure("waiting copy not removed", error));
                    }
                }
            }
            waiting.remove(blob_id);
        }
    }
    Ok(removed)
}
