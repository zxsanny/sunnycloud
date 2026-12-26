//! What a replayed batch can no longer learn from its receipt (`client_protocol.md` 2.4).

use std::collections::{HashMap, HashSet};

use sc_error::ErrorCode;
use sync_core_proto::{BatchEntry, EntryResult};
use uuid::Uuid;

use crate::error::SyncError;
use crate::request::RequestPath;
use crate::tree_ops::list_children;

/// The server answers `upload_session_gone` for a file that was never committed, and also for one that was when the
/// receipt has expired. The folder tells them apart: a file of the same name and content is the committed one, and
/// sending it again would make a conflict copy.
pub(super) async fn find_committed(
    path: &RequestPath,
    entries: &[BatchEntry],
    results: &mut [EntryResult],
) -> Result<(), SyncError> {
    let mut gone: HashMap<Uuid, Vec<usize>> = HashMap::new();
    for (index, (entry, result)) in entries.iter().zip(results.iter()).enumerate() {
        if matches!(result, EntryResult::EntryError { code } if code == ErrorCode::UploadSessionGone.as_str())
        {
            gone.entry(entry.parent).or_default().push(index);
        }
    }
    for (parent, mut missing) in gone {
        let mut taken = HashSet::new();
        let mut after = None;
        loop {
            let page = match list_children(path, parent, after.as_ref()).await {
                Ok(page) => page,
                // Nothing of the batch can be in a folder that is gone.
                Err(SyncError::NotFound) => break,
                Err(error) => return Err(error),
            };
            for item in page.items {
                let Some(revision_id) = item.current_revision else {
                    continue;
                };
                let found = missing.iter().position(|&index| {
                    entries[index].name == item.name
                        && item.content_hash == Some(entries[index].file_hash)
                });
                // One file answers for one entry only.
                if let Some(at) = found
                    && taken.insert(item.node_id)
                {
                    results[missing.swap_remove(at)] = EntryResult::Committed {
                        node_id: item.node_id,
                        revision_id,
                        conflict_copy: None,
                    };
                }
            }
            after = page.next;
            if after.is_none() || missing.is_empty() {
                break;
            }
        }
    }
    Ok(())
}
