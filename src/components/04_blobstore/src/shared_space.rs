//! What the blob volume can still take: the free space above the floor and, when this server has one, what is left of
//! its space limit, the most sunnycloud's files may take on it (set on the admin page, kept by `space_limits`). The writer admits files with it, and it is the space
//! people without a limit of their own share (07a's `SharedSpace`).

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use contracts::{BlobError, Fault, SharedSpace, async_trait};
use sc_observability::log_error;

use crate::config::BlobstoreConfig;
use crate::error::{BlobIds, blob_error_from_io};
use crate::stored::held_bytes;
use crate::writer::{admit, free_floor, volume_space};

/// How long a sum of the files is trusted, at least; a sum that took long is trusted `COST` times as long. Files
/// admitted since are added to it; files removed since count until the next sum, so the figure is never too low for
/// what this process wrote.
const TRUSTED: Duration = Duration::from_secs(30);
const COST: u32 = 20;

/// Needs neither the database nor the key ring, so a command that only reads quotas can build it. Without a blob root
/// every call fails.
pub struct BlobVolumeSpace {
    root: PathBuf,
    reserve: u64,
    reserve_percent: u64,
    cap: SpaceCap,
}

#[derive(Default)]
struct SpaceCap {
    /// `None` until a limit is set: the disk is the only limit then, and nothing is summed.
    limit: Mutex<Option<u64>>,
    held: Mutex<Held>,
    /// One sum at a time; the others wait for it and use it.
    measuring: Mutex<()>,
}

#[derive(Default)]
struct Held {
    /// The bytes of the last sum and of the files admitted since it began.
    bytes: u64,
    /// Bytes admitted since the process started, to know what came in while a sum ran.
    admitted: u64,
    trusted_until: Option<Instant>,
}

impl BlobVolumeSpace {
    pub fn new(config: &BlobstoreConfig) -> Self {
        BlobVolumeSpace {
            root: config.blob_root.as_deref().unwrap_or_default().into(),
            reserve: config.blob_free_reserve,
            reserve_percent: config.blob_free_reserve_percent,
            cap: SpaceCap::default(),
        }
    }

    /// Holds from the next file on. A limit below what the files take now removes none of them.
    pub fn set_limit(&self, limit: Option<u64>) {
        *self.cap.limit() = limit;
    }

    /// The size of the disk that holds the files, used or not.
    pub(crate) fn disk_bytes(&self) -> io::Result<u64> {
        if self.root.as_os_str().is_empty() {
            return Err(ErrorKind::InvalidInput.into());
        }
        Ok(volume_space(&self.root)?.total)
    }

    /// The most files may take: the disk without its floor, or the limit when that is less.
    pub(crate) fn total(&self) -> io::Result<u64> {
        let disk = self.disk_bytes()?;
        let usable = disk.saturating_sub(free_floor(self.reserve, self.reserve_percent, disk));
        Ok(self.cap.limit().map_or(usable, |limit| usable.min(limit)))
    }

    /// Free bytes above the floor, whatever the limit says.
    pub(crate) fn above_floor(&self) -> io::Result<u64> {
        let space = volume_space(&self.root)?;
        let floor = free_floor(self.reserve, self.reserve_percent, space.total);
        Ok(space.available.saturating_sub(floor))
    }

    /// Bytes still to be taken, never more than the writer admits.
    pub(crate) fn room(&self) -> io::Result<u64> {
        if self.root.as_os_str().is_empty() {
            return Err(ErrorKind::InvalidInput.into());
        }
        let disk = self.above_floor()?;
        if self.cap.left().is_some() && self.cap.never_measured() {
            self.cap.measure_when_old(&self.root)?;
        }
        Ok(self.cap.left().map_or(disk, |left| disk.min(left)))
    }

    /// Sums again when the sum is old, for the next reader; does nothing while another sum runs.
    pub(crate) fn refresh(&self) {
        let cap = &self.cap;
        if cap.left().is_none() {
            return;
        }
        // The guard is dropped at once: `measure_when_old` takes the lock itself.
        let idle = cap.measuring.try_lock().is_ok();
        if idle && let Err(error) = cap.measure_when_old(&self.root) {
            log_error!("blob files not summed", err = &error);
        }
    }

    /// Before the admission lock: a sum of the files can take long. Only the first file and one that would not fit ask
    /// for it.
    pub(crate) fn prepare(&self, needed: u64) -> io::Result<()> {
        match self.cap.left() {
            Some(left) if self.cap.never_measured() || left < needed => {
                self.cap.measure_when_old(&self.root)
            }
            _ => Ok(()),
        }
    }

    /// Under the admission lock: whether a file of `needed` bytes may be created.
    pub(crate) fn check(&self, needed: u64) -> Result<(), BlobError> {
        let space = volume_space(&self.root)
            .map_err(|error| blob_error_from_io(error, BlobIds::default()))?;
        let floor = free_floor(self.reserve, self.reserve_percent, space.total);
        admit(space.available, needed, floor)?;
        match self.cap.left() {
            Some(left) if left < needed => Err(BlobError::FreeSpaceFloor),
            _ => Ok(()),
        }
    }

    /// The file `check` let in exists now.
    pub(crate) fn admitted(&self, bytes: u64) {
        let mut held = self.cap.held();
        held.bytes = held.bytes.saturating_add(bytes);
        held.admitted = held.admitted.saturating_add(bytes);
    }
}

impl SpaceCap {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn limit(&self) -> MutexGuard<'_, Option<u64>> {
        self.limit.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the limit still lets in; `None` without a limit.
    fn left(&self) -> Option<u64> {
        let limit = *self.limit();
        limit.map(|limit| limit.saturating_sub(self.held().bytes))
    }

    fn never_measured(&self) -> bool {
        self.held().trusted_until.is_none()
    }

    fn measure_when_old(&self, root: &Path) -> io::Result<()> {
        let _measuring = self
            .measuring
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let before = {
            let held = self.held();
            if held
                .trusted_until
                .is_some_and(|until| Instant::now() < until)
            {
                return Ok(());
            }
            held.admitted
        };
        let start = Instant::now();
        let sum = held_bytes(root)?;
        let mut held = self.held();
        // A file admitted while the sum ran may be in both: too high until the next sum, never too low.
        held.bytes = sum.saturating_add(held.admitted.saturating_sub(before));
        held.trusted_until = Some(Instant::now() + TRUSTED.max(start.elapsed() * COST));
        Ok(())
    }
}

/// The port over a space the writer admits with as well, so a file counts the moment it is admitted.
pub struct SharedBlobSpace(pub Arc<BlobVolumeSpace>);

#[async_trait]
impl SharedSpace for SharedBlobSpace {
    async fn free_bytes(&self) -> Result<i64, Fault> {
        let space = Arc::clone(&self.0);
        let room = tokio::task::spawn_blocking(move || space.room()).await??;
        let space = Arc::clone(&self.0);
        // Not awaited: nobody waits for a sum of many files to see a page.
        drop(tokio::task::spawn_blocking(move || space.refresh()));
        Ok(i64::try_from(room).unwrap_or(i64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(root: PathBuf, reserve: u64, limit: Option<u64>) -> BlobVolumeSpace {
        BlobVolumeSpace {
            root,
            reserve,
            reserve_percent: 100,
            cap: SpaceCap {
                limit: Mutex::new(limit),
                ..SpaceCap::default()
            },
        }
    }

    #[test]
    fn the_room_is_what_the_volume_has_above_its_floor() {
        // Arrange
        let root = std::env::temp_dir();
        let total = volume_space(&root).expect("volume").total;

        // Act
        let without_floor = space(root.clone(), 0, None).room().expect("room");
        let all_floor = space(root, u64::MAX, None).room().expect("room");
        let unset = space(PathBuf::new(), 0, None).room();

        // Assert
        assert!(without_floor > 0 && without_floor <= total);
        assert_eq!(all_floor, 0);
        assert!(unset.is_err());
    }

    #[test]
    fn a_cap_counts_the_files_there_and_every_file_admitted_since() {
        // Arrange
        let root = std::env::temp_dir().join(format!("sc-cap-{}", uuid::Uuid::new_v4()));
        let file = crate::path::blob_path(&root, uuid::Uuid::new_v4());
        std::fs::create_dir_all(file.parent().expect("folder")).expect("folders");
        std::fs::write(&file, [0_u8; 600]).expect("file");
        let capped = space(root.clone(), 0, Some(1000));

        // Act
        capped.prepare(400).expect("sum");
        let fits = capped.check(400);
        let over = capped.check(401);
        capped.admitted(300);
        let after = (capped.room().expect("room"), capped.check(101));
        std::fs::remove_dir_all(&root).expect("removed");
        std::fs::create_dir(&root).expect("empty folder");
        capped.refresh();
        let trusted = capped.room().expect("room");
        capped.cap.held().trusted_until = Some(Instant::now());
        capped.refresh();
        let summed_again = capped.room().expect("room");
        capped.set_limit(Some(300));
        let lowered = (capped.room().expect("room"), capped.check(301));
        capped.set_limit(None);
        let removed = capped.check(1001);
        std::fs::remove_dir_all(&root).expect("removed");

        // Assert
        assert!(fits.is_ok());
        assert!(matches!(over, Err(BlobError::FreeSpaceFloor)));
        assert_eq!(after.0, 100);
        assert!(matches!(after.1, Err(BlobError::FreeSpaceFloor)));
        assert_eq!((trusted, summed_again), (100, 1000));
        assert_eq!(lowered.0, 300);
        assert!(matches!(lowered.1, Err(BlobError::FreeSpaceFloor)));
        assert!(removed.is_ok(), "{removed:?}");
    }
}
