//! The free space of the blob volume that people without a limit of their own share (07a's `SharedSpace`).

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use contracts::{Fault, SharedSpace, async_trait};

use crate::config::BlobstoreConfig;
use crate::writer::{free_floor, volume_space};

/// Needs neither the database nor the key ring, so a command that only reads quotas can build it. Without a blob root
/// every call fails.
pub struct BlobVolumeSpace {
    root: PathBuf,
    reserve: u64,
    reserve_percent: u64,
}

impl BlobVolumeSpace {
    pub fn new(config: &BlobstoreConfig) -> Self {
        BlobVolumeSpace {
            root: config.blob_root.as_deref().unwrap_or_default().into(),
            reserve: config.blob_free_reserve,
            reserve_percent: config.blob_free_reserve_percent,
        }
    }
}

/// What the writer's own check (`writer::admit`) still lets in.
fn room(root: &Path, reserve: u64, reserve_percent: u64) -> io::Result<i64> {
    if root.as_os_str().is_empty() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let space = volume_space(root)?;
    let floor = free_floor(reserve, reserve_percent, space.total);
    Ok(i64::try_from(space.available.saturating_sub(floor)).unwrap_or(i64::MAX))
}

#[async_trait]
impl SharedSpace for BlobVolumeSpace {
    async fn free_bytes(&self) -> Result<i64, Fault> {
        let root = self.root.clone();
        let (reserve, percent) = (self.reserve, self.reserve_percent);
        Ok(tokio::task::spawn_blocking(move || room(&root, reserve, percent)).await??)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_is_what_the_volume_has_above_its_floor() {
        // Arrange
        let root = std::env::temp_dir();
        let total = volume_space(&root).expect("volume").total;

        // Act
        let without_floor = room(&root, 0, 100).expect("room");
        let all_floor = room(&root, u64::MAX, 100).expect("room");
        let unset = room(Path::new(""), 0, 0);

        // Assert
        assert!(without_floor > 0 && without_floor.unsigned_abs() <= total);
        assert_eq!(all_floor, 0);
        assert!(unset.is_err());
    }
}
