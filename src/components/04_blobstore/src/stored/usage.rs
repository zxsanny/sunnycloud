//! The volume's usage for a data server's space rules: held bytes are the lengths of the installed blob files, found
//! by walking `blobs/<aa>/<bb>` as the orphan sweeper does and counting only names that are a blob id in their own
//! prefix folder (a staged candidate `<id>.stage-*`, a parked `<id>.gc` and anything foreign are left out); free bytes
//! are what the writer's floor check sees. Blocking; the port runs it on the blocking pool.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use contracts::VolumeUsage;

use crate::path::parse_blob_id;
use crate::writer::volume_space;

pub(super) fn volume_usage(root: &Path) -> io::Result<VolumeUsage> {
    let free_bytes = volume_space(root)?.available;
    let held_bytes = held_bytes(root)?;
    Ok(VolumeUsage {
        held_bytes,
        free_bytes,
    })
}

/// The summed lengths of the blob files below `root`. An absent `blobs` folder (a volume nothing was written to yet)
/// holds nothing; any other failure is an error, so the caller never works from a partial sum. A file or folder that
/// goes away during the walk (collected or removed meanwhile) no longer counts.
pub(crate) fn held_bytes(root: &Path) -> io::Result<u64> {
    drop(fs::read_dir(root)?);
    let mut total: u64 = 0;
    for high in hex_folders(&root.join("blobs"))? {
        for low in hex_folders(&root.join("blobs").join(&high))? {
            let folder = root.join("blobs").join(&high).join(&low);
            total = total.saturating_add(folder_bytes(&folder, &format!("{high}{low}"))?);
        }
    }
    Ok(total)
}

/// The names of the sub-folders of `dir` that are two lowercase hex digits, the spelling of a prefix folder.
pub(super) fn hex_folders(dir: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let is_prefix = name.len() == 2
            && name
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if is_prefix && is_dir(&entry)? {
            names.push(name);
        }
    }
    Ok(names)
}

fn is_dir(entry: &fs::DirEntry) -> io::Result<bool> {
    match entry.file_type() {
        Ok(kind) => Ok(kind.is_dir()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// The lengths of the regular files in one prefix folder whose name is a blob id starting with `prefix`.
fn folder_bytes(folder: &Path, prefix: &str) -> io::Result<u64> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut total: u64 = 0;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let is_blob = name
            .to_str()
            .is_some_and(|text| text.starts_with(prefix) && parse_blob_id(text).is_ok());
        if !is_blob {
            continue;
        }
        match fs::symlink_metadata(entry.path()) {
            Ok(meta) if meta.is_file() => total = total.saturating_add(meta.len()),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(total)
}
