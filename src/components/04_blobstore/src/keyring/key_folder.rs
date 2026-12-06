//! The key folder of a data server: one file per key id (`<id>.key`, the 32 raw key bytes) and `current` (the
//! current key id as decimal text), all readable by the owner only.
//!
//! A key file counts only when the blob volume's `.keycheck` holds an entry for its id. An install writes the key
//! files first and the key check last, so a key file the key check does not know is an install that did not
//! finish, and the start loads the previous set.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{DirBuilder, Permissions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use contracts::KeyError;
use zeroize::Zeroizing;

use super::keycheck::KeyCheck;
use super::secret::MASTER_KEY_LEN;
use crate::error::key_error_from_volume;
use crate::volume_file::replace_file;

const KEY_SUFFIX: &str = ".key";
const CURRENT_FILE: &str = "current";

/// The paths of the key files in `folder` whose id `check` knows, by id; only the plain decimal name counts (`1.key`,
/// not `01.key` or `+1.key`), so a stray file never stands in for a key. A folder that does not exist is
/// `FileMissing`.
pub(crate) async fn committed_key_paths(
    folder: &Path,
    check: &KeyCheck,
) -> Result<BTreeMap<i16, PathBuf>, KeyError> {
    let known: BTreeSet<i16> = check.ids().collect();
    let mut entries = match tokio::fs::read_dir(folder).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(KeyError::FileMissing),
        Err(error) => return Err(key_error_from_volume(error)),
    };
    let mut paths = BTreeMap::new();
    while let Some(entry) = entries.next_entry().await.map_err(key_error_from_volume)? {
        let name = entry.file_name();
        let id = name
            .to_str()
            .and_then(|name| name.strip_suffix(KEY_SUFFIX))
            .and_then(|id| {
                id.parse::<i16>()
                    .ok()
                    .filter(|parsed| parsed.to_string() == id)
            });
        if let Some(id) = id.filter(|id| known.contains(id)) {
            paths.insert(id, entry.path());
        }
    }
    Ok(paths)
}

/// The id in `current`; `None` when the file is absent.
pub(crate) async fn read_current(folder: &Path) -> Result<Option<i16>, KeyError> {
    match tokio::fs::read_to_string(folder.join(CURRENT_FILE)).await {
        Ok(text) => text
            .trim()
            .parse::<i16>()
            .map(Some)
            .map_err(|_| key_error_from_volume(io::Error::from(ErrorKind::InvalidData))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(key_error_from_volume(error)),
    }
}

/// Writes one file per key, each atomically and synced; creates `folder` (owner only) when it does not exist.
pub(crate) async fn write_keys(
    folder: &Path,
    keys: Vec<(i16, Zeroizing<[u8; MASTER_KEY_LEN]>)>,
) -> io::Result<()> {
    let folder = folder.to_path_buf();
    run_blocking(move || {
        match DirBuilder::new().mode(0o700).create(&folder) {
            Ok(()) => {}
            // A folder made by hand keeps no wider mode than a created one.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                std::fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
            }
            Err(error) => return Err(error),
        }
        for (id, bytes) in &keys {
            replace_file(&folder, &format!("{id}{KEY_SUFFIX}"), bytes.as_slice())?;
        }
        Ok(())
    })
    .await
}

/// Replaces `current` atomically.
pub(crate) async fn write_current(folder: &Path, id: i16) -> io::Result<()> {
    let folder = folder.to_path_buf();
    run_blocking(move || replace_file(&folder, CURRENT_FILE, id.to_string().as_bytes())).await
}

async fn run_blocking(job: impl FnOnce() -> io::Result<()> + Send + 'static) -> io::Result<()> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|_| io::Error::other("key folder write did not finish"))?
}
