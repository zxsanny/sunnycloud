use super::ApplierSetup;
use super::pass::join;
use crate::delete_guard::RootCheck;
use crate::local_index::EntryState;
use crate::pair_worker::{PairServer, Seen, Stop, look};
use crate::platform_fs::{EntryKind, FsError, PlatformFs, TEMP_PREFIX};

/// Puts right what a stop left: a download between its entry and its name, and temp files. False without the root:
/// then nothing can be said about a file.
pub(super) fn recover<F: PlatformFs, S: PairServer>(
    setup: &ApplierSetup<F, S>,
) -> Result<bool, Stop> {
    let (fs, index, pair_id) = (setup.fs.as_ref(), &setup.index, setup.pair_id);
    if setup.guard.check_root(fs, pair_id)? != RootCheck::Healthy {
        return Ok(false);
    }
    let pair = index.get_pair(pair_id)?.ok_or(Stop::NoPair)?;
    let root = fs.open_root(pair.local_root.as_ref())?;
    {
        // A run from before a restart of the pair may be between the entry and the name of a file.
        let _link = setup.link.lock();
        settle_writes(setup, &root)?;
    }
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        let listing = fs.walk_folder(&root, &folder);
        let listing = match listing {
            Ok(listing) => listing,
            Err(error) => {
                tracing::debug!(pair_id, %error, "a folder is not searched for temp files");
                continue;
            }
        };
        for found in listing.entries {
            let is_temp = found.name.starts_with(TEMP_PREFIX);
            let path = join(&folder, &found.name);
            match found.stat.kind {
                EntryKind::Dir if !is_temp => folders.push(path),
                // With an entry it waits here for its own row.
                EntryKind::File if is_temp && index.get_entry(pair_id, &path)?.is_none() => {
                    // The trash of Windows gives a file a second name while it works.
                    let only_copy = index
                        .find_by_file_id(pair_id, found.stat.id)?
                        .into_iter()
                        .find(|e| {
                            e.state == EntryState::Synced
                                && matches!(look(fs, &root, &e.rel_path), Seen::Gone)
                        });
                    log(match only_copy {
                        Some(entry) => fs.rename_new(&root, &path, &entry.rel_path),
                        None => fs.remove_stale_temp(&root, &path),
                    });
                }
                _ => {}
            }
        }
    }
    Ok(true)
}

/// The entry of a download says what is on disk again: the new file when it has its name, else the old one.
pub(crate) fn settle_writes<F: PlatformFs, S>(
    setup: &ApplierSetup<F, S>,
    root: &F::Dir,
) -> Result<(), Stop> {
    let (fs, index, pair_id) = (setup.fs.as_ref(), &setup.index, setup.pair_id);
    for node in index.unfinished_writes(pair_id)? {
        let entries = index.find_by_node(pair_id, node)?;
        let has_its_name = entries.iter().any(
            |e| matches!(look(fs, root, &e.rel_path), Seen::There(stat) if stat.id == e.file_id),
        );
        if has_its_name {
            index.keep_write(pair_id, node)?;
        } else {
            index.undo_write(pair_id, node)?;
        }
    }
    Ok(())
}

fn log(result: Result<(), FsError>) {
    if let Err(error) = result {
        tracing::warn!(%error, "a temp file of an earlier run stays");
    }
}
