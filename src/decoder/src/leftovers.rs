//! Removes what the runner's user left on the scratch mount (10 section 3, containment). The supervisor is another
//! user: it cannot delete an entry of the runner's user in the sticky root, nor empty a folder of that user's that
//! its group cannot write. The owner can. Call it only when no media child is alive: at start and after the kill-all.

use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use sc_observability::log_error;

use crate::sys;

/// Best effort: what cannot go is logged, in one line, and tried again at the next call.
pub fn remove_leftovers(scratch_root: &Path) {
    if let Err(error) = sweep(scratch_root, sys::effective_uid()) {
        log_error!("leftover scratch entries not removed", err = &error);
    }
}

fn sweep(root: &Path, runner: u32) -> io::Result<()> {
    // One user for the supervisor and the runner (a development host): the supervisor's live job folder would count
    // as the runner's, and the supervisor can delete everything itself.
    if fs::metadata(root)?.uid() == runner {
        return Ok(());
    }
    purge(root, true, &|entry| entry.uid() == runner)
}

/// Removes from `dir` every folder that is the runner's, at any depth, and in the root every entry that is. A file
/// of the runner's in another's folder stays: the supervisor reads its outputs there and can delete them.
fn purge(dir: &Path, in_root: bool, mine: &impl Fn(&Metadata) -> bool) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        // Another user's folder that the runner cannot list (`lost+found`) holds nothing the runner made.
        Err(error) if !in_root && error.kind() == io::ErrorKind::PermissionDenied => return Ok(()),
        listed => listed?,
    };
    let mut outcome = Ok(());
    for entry in entries {
        let removed = entry.and_then(|entry| {
            // `DirEntry::metadata` does not follow a symlink.
            let meta = entry.metadata()?;
            match (meta.is_dir(), mine(&meta)) {
                (true, true) => remove_tree(&entry.path()),
                (true, false) => purge(&entry.path(), false, mine),
                (false, true) if in_root => fs::remove_file(entry.path()),
                (false, _) => Ok(()),
            }
        });
        match removed {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                outcome = outcome.and(Err(error));
            }
            _ => {}
        }
    }
    outcome
}

/// Removes a folder of the runner's user with all in it, whatever modes were set and without following a symlink.
/// Folders found below are moved up into `top` before they are emptied, so no depth of nesting exhausts the stack,
/// the open files or the path length.
pub(crate) fn remove_tree(top: &Path) -> io::Result<()> {
    let mut pending = Vec::new();
    let mut moved = 0;
    empty(top, |folder| {
        pending.push(folder);
        Ok(())
    })?;
    while let Some(folder) = pending.pop() {
        empty(&folder, |below| {
            let target = free_name(top, &mut moved);
            fs::rename(below, &target)?;
            pending.push(target);
            Ok(())
        })?;
        fs::remove_dir(&folder)?;
    }
    fs::remove_dir(top)
}

/// Deletes the files and links in `folder` and hands each folder in it to `keep`, open to its owner.
fn empty(folder: &Path, mut keep: impl FnMut(PathBuf) -> io::Result<()>) -> io::Result<()> {
    open_to_owner(folder)?;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            // Moving a folder to another parent takes write permission on the folder itself.
            open_to_owner(&entry.path())?;
            keep(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn open_to_owner(folder: &Path) -> io::Result<()> {
    let mode = fs::symlink_metadata(folder)?.permissions().mode();
    match fs::set_permissions(folder, Permissions::from_mode(mode | 0o700)) {
        // The supervisor's `out/` moved into a folder of the runner's: its group may write in it already.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(()),
        other => other,
    }
}

fn free_name(top: &Path, next: &mut u64) -> PathBuf {
    loop {
        let name = top.join(format!("moved-{next}"));
        *next += 1;
        if fs::symlink_metadata(&name).is_err() {
            return name;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::os::unix::fs::symlink;

    use tempfile::TempDir;

    use super::*;

    fn file(path: &Path) {
        fs::write(path, b"x").expect("file");
    }

    fn folder(path: &Path) {
        fs::create_dir(path).expect("folder");
    }

    /// A folder with a file in it that its owner took the write permission from.
    fn held_folder(path: &Path) {
        folder(path);
        file(&path.join("f"));
        fs::set_permissions(path, Permissions::from_mode(0o500)).expect("mode");
    }

    fn inodes(paths: &[PathBuf]) -> HashSet<u64> {
        paths
            .iter()
            .map(|path| fs::symlink_metadata(path).expect("stat").ino())
            .collect()
    }

    fn exists(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    #[test]
    fn the_runners_leftovers_go_and_the_supervisors_entries_and_outputs_stay() {
        // Arrange
        let scratch = TempDir::new().expect("scratch");
        let outside = TempDir::new().expect("outside");
        file(&outside.path().join("kept"));
        let job = scratch.path().join("job");
        for made_by_supervisor in [job.clone(), job.join("in"), job.join("out")] {
            folder(&made_by_supervisor);
        }
        file(&job.join("in/source"));
        let output = job.join("out/result.webp");
        file(&output);
        let stray = scratch.path().join("stray");
        file(&stray);
        let beside = job.join("out/held");
        held_folder(&beside);
        symlink(outside.path(), job.join("work")).expect("link");
        let replaced = job.join("other");
        held_folder(&replaced);
        fs::set_permissions(&replaced, Permissions::from_mode(0o700)).expect("mode");
        symlink(outside.path(), replaced.join("link")).expect("link");
        held_folder(&replaced.join("deeper"));
        fs::set_permissions(&replaced, Permissions::from_mode(0o000)).expect("mode");
        let runners = inodes(&[
            stray.clone(),
            output.clone(),
            beside.clone(),
            replaced.clone(),
        ]);

        // Act
        let result = purge(scratch.path(), true, &|meta| runners.contains(&meta.ino()));

        // Assert
        result.expect("purge");
        assert_eq!(
            [&stray, &beside, &replaced].map(|path| exists(path)),
            [false; 3]
        );
        assert!(exists(&job.join("in/source")) && exists(&output));
        assert!(exists(&outside.path().join("kept")));
    }

    #[test]
    fn a_tree_nested_far_past_the_path_length_is_removed() {
        // Arrange
        let scratch = TempDir::new().expect("scratch");
        let (top, wrap) = (scratch.path().join("top"), scratch.path().join("wrap"));
        folder(&top);
        for _ in 0..5_000 {
            folder(&wrap);
            fs::rename(&top, wrap.join("moved-0")).expect("nest");
            fs::rename(&wrap, &top).expect("rename");
        }

        // Act
        let result = remove_tree(&top);

        // Assert
        result.expect("remove");
        assert!(!exists(&top));
    }

    #[test]
    fn a_root_the_runner_owns_is_left_alone() {
        // Arrange
        let scratch = TempDir::new().expect("scratch");
        let job = scratch.path().join("job");
        folder(&job);

        // Act
        let result = sweep(scratch.path(), sys::effective_uid());

        // Assert
        result.expect("sweep");
        assert!(exists(&job));
    }
}
