//! What an earlier enrolment left on disk. After a revoke or a restore the data server enrols under a new id; the
//! folders of the old id under the receiver's state root, the copy staging root and the book root
//! (`<root>/<old id>/`) are no longer read by anything. The run loop (AZ-4521) calls [`clear_old_enrolments`] after
//! a join. Only folders whose name is a data server id are touched; anything else under the roots stays.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use uuid::Uuid;

/// Removes `<root>/<id>/` for every `id` other than `current`, under each of `roots`; an absent root holds nothing.
/// Returns the folders removed.
pub fn clear_old_enrolments(current: Uuid, roots: &[&Path]) -> io::Result<u64> {
    let mut removed = 0;
    for root in roots {
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| Uuid::try_parse(name).ok())
            else {
                continue;
            };
            if id == current || !entry.file_type()?.is_dir() {
                continue;
            }
            fs::remove_dir_all(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}
