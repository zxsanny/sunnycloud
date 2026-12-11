//! The paged lists of files: skipped, escaped, and not synced.

use std::collections::BTreeMap;
use std::ops::Bound;

use ipc_schema::{EscapedEntry, PageToken, PairId, ProblemEntry, ProblemReason, SkippedEntry};
use serde::Serialize;

use crate::local_changes::FrontStatus;
use crate::local_index::{Entry, IndexError, LocalIndexStore, Problem};

const PAGE_ITEMS: usize = 500;
/// A control character takes 6 bytes in JSON, and the window refuses an answer above 1 MiB.
const PAGE_BYTES: usize = 256 * 1024;

/// By pair and path, so a page goes on where the last one ended also when the list changed meanwhile.
pub(super) type Listed<T> = BTreeMap<(i64, String), T>;

/// `None` for a token that is not one of ours.
pub(super) fn page<T: Serialize>(
    list: Listed<T>,
    after: Option<&PageToken>,
) -> Option<(Vec<T>, Option<PageToken>)> {
    let from = match after {
        None => Bound::Unbounded,
        Some(token) => {
            let (pair_id, path) = token.0.split_once(':')?;
            Bound::Excluded((pair_id.parse().ok()?, path.to_owned()))
        }
    };
    let mut items = Vec::new();
    let mut bytes = 0;
    let mut last = None;
    for (key, item) in list
        .into_iter()
        .skip_while(|(key, _)| matches!(&from, Bound::Excluded(from) if key <= from))
    {
        bytes += serde_json::to_vec(&item).map_or(0, |json| json.len());
        if last.is_some() && (items.len() == PAGE_ITEMS || bytes > PAGE_BYTES) {
            let next =
                last.map(|(pair_id, path): (i64, String)| PageToken(format!("{pair_id}:{path}")));
            return Some((items, next));
        }
        items.push(item);
        last = Some(key);
    }
    Some((items, None))
}

pub(super) fn skipped(pair_id: i64, front: &FrontStatus) -> Listed<SkippedEntry> {
    let entries = front.skipped.iter().map(|(path, reason)| {
        let entry = SkippedEntry {
            pair_id: PairId(pair_id),
            rel_path: path.clone(),
            reason: *reason,
        };
        ((pair_id, path.clone()), entry)
    });
    entries.collect()
}

pub(super) fn escaped(
    index: &LocalIndexStore,
    pair_id: i64,
) -> Result<Listed<EscapedEntry>, IndexError> {
    let entries = index.escaped_entries(pair_id)?.into_iter().map(|entry| {
        let saved_name = entry.rel_path.rsplit('/').next().unwrap_or_default();
        let listed = EscapedEntry {
            pair_id: PairId(pair_id),
            original_name: entry.server_name().to_owned(),
            saved_name: saved_name.to_owned(),
            rel_path: entry.rel_path.clone(),
        };
        ((pair_id, entry.rel_path), listed)
    });
    Ok(entries.collect())
}

/// The refused files of the index and the names that are refused before they get there. Each path is there once.
pub(super) fn problems(
    index: &LocalIndexStore,
    pair_id: i64,
    front: &FrontStatus,
) -> Result<Listed<ProblemEntry>, IndexError> {
    let stored = index.entries_with_problem(pair_id)?.into_iter();
    let stored = stored.map(|entry| {
        let reason = reason(&entry);
        (entry.rel_path, reason)
    });
    let rejected = front.rejected.iter();
    let rejected = rejected.map(|path| (path.clone(), ProblemReason::InvalidName));
    let entries = stored.chain(rejected).map(|(rel_path, reason)| {
        let entry = ProblemEntry {
            pair_id: PairId(pair_id),
            rel_path: rel_path.clone(),
            reason,
        };
        ((pair_id, rel_path), entry)
    });
    Ok(entries.collect())
}

fn reason(entry: &Entry) -> ProblemReason {
    match entry.problem {
        Some(Problem::InvalidName) => ProblemReason::InvalidName,
        Some(Problem::NameConflict) => ProblemReason::NameConflict,
        Some(Problem::QuotaExceeded) => ProblemReason::QuotaExceeded,
        Some(Problem::SizeTooLarge) => ProblemReason::SizeTooLarge,
        Some(Problem::SessionCapReached) => ProblemReason::SessionCapReached,
        Some(Problem::ParentGone) => ProblemReason::ParentGone,
        Some(Problem::TrashUnavailable) => ProblemReason::TrashUnavailable,
        Some(Problem::Refused) | None => ProblemReason::Other,
    }
}

pub(super) struct Counts {
    pub skipped: u64,
    pub escaped: u64,
    pub problems: u64,
}

/// The lengths of the three lists, without building them.
pub(super) fn counts(
    index: &LocalIndexStore,
    pair_id: i64,
    front: &FrontStatus,
) -> Result<Counts, IndexError> {
    let (mut problems, escaped) = index.counts(pair_id)?;
    for path in front.rejected.iter() {
        let entry = index.get_entry(pair_id, path)?;
        if entry.is_none_or(|entry| entry.problem.is_none()) {
            problems += 1;
        }
    }
    Ok(Counts {
        skipped: front.skipped.len() as u64,
        escaped,
        problems,
    })
}
