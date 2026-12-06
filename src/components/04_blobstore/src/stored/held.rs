//! The held copies of a data server's volume: their ids in id order, a page at a time, and the removal of one held
//! copy. Ids are walked as `usage.rs` walks the volume (`blobs/<aa>/<bb>`, only names that are a blob id in their own
//! prefix folder: no staged candidate, parked `.gc` file or foreign name). The lowercase hyphenated spelling sorts as
//! the id does, so walking the prefix folders and the names in text order gives id order. Blocking; the port runs
//! these on the blocking pool.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use uuid::Uuid;

use super::usage::hex_folders;
use crate::path::{blob_path, parse_blob_id};
use crate::writer::sync_folder;

/// At most `limit` held ids after `after` (from the first when `None`), in id order. An absent `blobs` folder holds
/// nothing; an unreadable blob root or folder is an error, so a caller never takes a partial page for the end.
pub(super) fn held_ids(root: &Path, after: Option<Uuid>, limit: usize) -> io::Result<Vec<Uuid>> {
    drop(fs::read_dir(root)?);
    let mut ids = Vec::new();
    if limit == 0 {
        return Ok(ids);
    }
    let mut buffer = Uuid::encode_buffer();
    let after_text: Option<String> =
        after.map(|id| id.hyphenated().encode_lower(&mut buffer).to_owned());
    let (after_high, after_low) = match &after_text {
        Some(text) => (Some(&text[0..2]), Some(&text[2..4])),
        None => (None, None),
    };
    let blobs = root.join("blobs");
    let mut highs = hex_folders(&blobs)?;
    highs.sort();
    for high in highs {
        if after_high.is_some_and(|start| high.as_str() < start) {
            continue;
        }
        let mut lows = hex_folders(&blobs.join(&high))?;
        lows.sort();
        for low in lows {
            if after_high == Some(high.as_str())
                && after_low.is_some_and(|start| low.as_str() < start)
            {
                continue;
            }
            let folder = blobs.join(&high).join(&low);
            for id in folder_ids(&folder, &format!("{high}{low}"))? {
                if after.is_some_and(|start| id <= start) {
                    continue;
                }
                ids.push(id);
                if ids.len() >= limit {
                    return Ok(ids);
                }
            }
        }
    }
    Ok(ids)
}

/// The blob ids of the regular files in one prefix folder, sorted.
fn folder_ids(folder: &Path, prefix: &str) -> io::Result<Vec<Uuid>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .filter(|text| text.starts_with(prefix))
            .and_then(|text| parse_blob_id(text).ok())
        else {
            continue;
        };
        match fs::symlink_metadata(entry.path()) {
            Ok(meta) if meta.is_file() => ids.push(id),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    ids.sort();
    Ok(ids)
}

/// Removes the held copy of `blob_id` and syncs its folder; `NotFound` when it is absent.
pub(super) fn remove_held(root: &Path, blob_id: Uuid) -> io::Result<()> {
    let path = blob_path(root, blob_id);
    fs::remove_file(&path)?;
    match path.parent() {
        Some(folder) => sync_folder(folder),
        None => Ok(()),
    }
}
