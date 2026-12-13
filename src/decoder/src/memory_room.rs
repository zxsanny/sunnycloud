//! The room left under the memory limit of the runner's container.
//!
//! The kernel's OOM killer is no safe stop for a media child: it kills the child, and while the
//! child's memory is still being freed the next allocation that fails makes it kill again, and the
//! largest process left is the runner. That ends a job with no answer and with its `work/` still
//! there. So the guard stops the child while there is still room.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sc_observability::log_warn;

/// Where a container sees its own cgroup.
const CGROUP: &str = "/sys/fs/cgroup";
/// Kept free under the limit: the runner's own memory, and what a child takes between two looks.
const RESERVE: u64 = 64 << 20;
/// The parts of `memory.current` the kernel gives back when asked: a long video fills the
/// container with page cache, and that is not a reason to stop its encoder.
const RECLAIMABLE: [&str; 3] = ["inactive_file", "active_file", "slab_reclaimable"];

#[derive(Debug)]
pub(crate) struct MemoryRoom {
    cgroup: PathBuf,
    /// Used bytes above this leave no room.
    mark: u64,
}

impl MemoryRoom {
    /// `None` outside a container with a memory limit.
    pub(crate) fn of_this_container() -> Option<Self> {
        match Self::of(Path::new(CGROUP)) {
            Ok(room) => room,
            Err(error) => {
                log_warn!("cannot read the container's memory limit", err = &error);
                None
            }
        }
    }

    pub(crate) fn of(cgroup: &Path) -> io::Result<Option<Self>> {
        let limit = match fs::read_to_string(cgroup.join("memory.max")) {
            Ok(limit) => limit,
            // The root of a host's cgroup tree has no such file.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if limit.trim() == "max" {
            return Ok(None);
        }
        Ok(Some(Self {
            cgroup: cgroup.to_owned(),
            mark: bytes(&limit)?.saturating_sub(RESERVE),
        }))
    }

    pub(crate) fn is_used_up(&self) -> io::Result<bool> {
        let current = bytes(&fs::read_to_string(self.cgroup.join("memory.current"))?)?;
        if current <= self.mark {
            return Ok(false);
        }
        let stat = fs::read_to_string(self.cgroup.join("memory.stat"))?;
        let mut used = current;
        for line in stat.lines() {
            if let Some((name, value)) = line.split_once(' ')
                && RECLAIMABLE.contains(&name)
            {
                used = used.saturating_sub(bytes(value)?);
            }
        }
        Ok(used > self.mark)
    }
}

fn bytes(text: &str) -> io::Result<u64> {
    text.trim()
        .parse()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const MIB: u64 = 1 << 20;

    /// A cgroup folder with a limit of 2 GiB and this use of it.
    fn cgroup(current: u64, anon: u64, page_cache: u64) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("cgroup folder");
        let write = |name: &str, content: String| {
            fs::write(dir.path().join(name), content).expect("write a cgroup file");
        };
        write("memory.max", format!("{}\n", 2048 * MIB));
        write("memory.current", format!("{current}\n"));
        write(
            "memory.stat",
            format!("anon {anon}\ninactive_file {page_cache}\nactive_file 0\n"),
        );
        dir
    }

    fn used_up(current: u64, anon: u64, page_cache: u64) -> bool {
        let dir = cgroup(current, anon, page_cache);
        let room = MemoryRoom::of(dir.path())
            .expect("read the limit")
            .expect("a limit");
        room.is_used_up().expect("read the use")
    }

    #[test]
    fn memory_within_the_reserve_of_the_limit_leaves_no_room() {
        assert!(used_up(2000 * MIB, 2000 * MIB, 0));
    }

    #[test]
    fn page_cache_that_fills_the_container_does_not_use_up_the_room() {
        assert!(!used_up(2047 * MIB, 300 * MIB, 1747 * MIB));
    }

    #[test]
    fn a_cgroup_without_a_limit_has_no_room_to_keep() {
        // Arrange
        let dir = tempfile::tempdir().expect("cgroup folder");
        fs::write(dir.path().join("memory.max"), "max\n").expect("write memory.max");

        // Act
        let room = MemoryRoom::of(dir.path()).expect("read the limit");

        // Assert
        assert!(room.is_none());
    }
}
