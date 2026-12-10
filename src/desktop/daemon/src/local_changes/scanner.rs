//! Finds what differs between the disk and the index: one directory listing per folder, no file opened and no
//! symlink followed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ipc_schema::SkipReason;

use super::rejected::rejected_part;
use super::rules::Rules;
use super::settler::Observed;
use crate::local_index::{Entry, EntryState};
use crate::platform_fs::{EntryKind, FileStat, FsError, PlatformFs};

#[derive(Debug, Default)]
pub struct ScanReport {
    pub changed: Vec<(String, Observed)>,
    /// What is never synced, by path.
    pub skipped: BTreeMap<String, SkipReason>,
    /// Files and folders whose name no server accepts. What is in such a folder is not looked at.
    pub rejected: BTreeSet<String>,
    /// Names that are not valid UTF-8.
    pub unrepresentable: u64,
}

/// Scans the directory `below` (empty: the whole pair). `indexed` holds the entries below it. Fails only when
/// `below` itself cannot be listed: then nothing is known, least of all that files are gone.
pub fn scan<F: PlatformFs>(
    fs: &F,
    root: &F::Dir,
    rules: &Rules,
    below: &str,
    indexed: Vec<Entry>,
) -> Result<ScanReport, FsError> {
    let mut report = ScanReport::default();
    let mut unseen: HashMap<String, Entry> = indexed
        .into_iter()
        .map(|e| (e.rel_path.clone(), e))
        .collect();
    let mut unreadable: Vec<String> = Vec::new();
    let mut folders = vec![below.to_owned()];
    while let Some(folder) = folders.pop() {
        let listing = fs.walk_folder(root, &folder);
        let listing = match listing {
            Ok(listing) => listing,
            Err(error) if folder == below => return Err(error),
            // Removed or replaced by a link since its parent was listed: what was in it is gone.
            Err(error) if error.is_not_found() || matches!(error, FsError::EscapesRoot) => continue,
            Err(error) => {
                tracing::warn!(%error, "a folder cannot be listed; its files keep their state");
                unreadable.push(format!("{folder}/"));
                continue;
            }
        };
        report.unrepresentable += listing.unrepresentable;
        for entry in listing.entries {
            let path = if folder.is_empty() {
                entry.name
            } else {
                format!("{folder}/{}", entry.name)
            };
            let known = unseen.remove(&path);
            let is_dir = entry.stat.kind == EntryKind::Dir;
            if rules.excludes(&path, is_dir) {
                continue;
            }
            if rejected_part(&path).is_some() {
                report.rejected.insert(path);
                continue;
            }
            let seen = observed(&entry.stat);
            if let Observed::Skipped(reason) = seen {
                report.skipped.insert(path.clone(), reason);
                let is_news = known.as_ref().is_some_and(|known| {
                    reason != SkipReason::Placeholder
                        || known.state != EntryState::SkippedPlaceholder
                });
                if reason == SkipReason::Placeholder {
                    // It may be a folder, and what is in it cannot be listed without its cloud.
                    unreadable.push(format!("{path}/"));
                }
                if !is_news {
                    continue;
                }
            }
            if known.is_none_or(|known| differs(&known, &entry.stat)) {
                report.changed.push((path.clone(), seen));
            }
            if is_dir {
                folders.push(path);
            }
        }
    }
    let gone = unseen.into_values().filter(|e| {
        !rules.excludes(&e.rel_path, is_folder(e))
            && !unreadable.iter().any(|u| e.rel_path.starts_with(u))
    });
    report
        .changed
        .extend(gone.map(|e| (e.rel_path, Observed::Gone)));
    Ok(report)
}

pub(super) fn observed(stat: &FileStat) -> Observed {
    match stat.kind {
        EntryKind::File => Observed::File {
            size: stat.size,
            mtime_ns: stat.mtime_ns,
        },
        EntryKind::Dir => Observed::Dir,
        EntryKind::Symlink => Observed::Skipped(SkipReason::Symlink),
        EntryKind::Junction => Observed::Skipped(SkipReason::Junction),
        EntryKind::Placeholder => Observed::Skipped(SkipReason::Placeholder),
        EntryKind::Fifo | EntryKind::Socket | EntryKind::Device | EntryKind::Other => {
            Observed::Skipped(SkipReason::SpecialFile)
        }
    }
}

/// Only files have a content hash.
pub(super) fn is_folder(entry: &Entry) -> bool {
    entry.content_hash.is_none()
}

fn differs(known: &Entry, stat: &FileStat) -> bool {
    // Unfinished work from before a restart, and a placeholder that may be on disk by now.
    if matches!(
        known.state,
        EntryState::Dirty | EntryState::SkippedPlaceholder
    ) {
        return true;
    }
    known.file_id != stat.id
        || match stat.kind {
            EntryKind::File => known.size != stat.size || known.mtime_ns != stat.mtime_ns,
            // A folder's own size and time say nothing: its content is compared entry by entry.
            EntryKind::Dir => !is_folder(known),
            _ => true,
        }
}
