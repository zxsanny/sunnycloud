//! A candidate on its way in. It is written beside the blob file under `<id>.stage-<random>`, a name the reader, the
//! scrub, GC and the orphan sweeper never take for a blob, made durable, checked, and only then renamed over the blob
//! file, after which the folder is synced. Until that rename nothing of it counts as present; a cut offer leaves at
//! most a staged file under its own name, which no later step reads. Each offer stages under its own name, so two
//! offers for one blob never write into one file.

use std::fs::{self, File, OpenOptions};
use std::future::poll_fn;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use contracts::{BlobError, ByteStream, StreamError};
use sc_observability::log_error;
use uuid::Uuid;

use crate::error::{BlobIds, blob_error_from_io, blob_io_failure, io_fault};
use crate::path::blob_path;
use crate::reader::file::blob_ids;
use crate::writer::{create_folders, sync_folder};

/// Received bytes are written in pieces of at most this size, one blocking job each.
const FLUSH_AT: usize = 1 << 20;

#[derive(Clone)]
pub(super) struct Stage {
    path: PathBuf,
    target: PathBuf,
    folder: PathBuf,
    blob_id: Uuid,
}

impl Stage {
    /// Blocking. Creates the blob's folders when absent and a new, empty staging file.
    pub fn create(root: &Path, blob_id: Uuid) -> Result<(Stage, File), BlobError> {
        let ids = blob_ids(blob_id);
        let target = blob_path(root, blob_id);
        let folder = target
            .parent()
            .ok_or_else(|| blob_io_failure(ErrorKind::InvalidInput, ids))?
            .to_path_buf();
        create_folders(root, &folder).map_err(|error| blob_error_from_io(error, ids))?;
        let mut suffix = [0_u8; 8];
        getrandom::fill(&mut suffix).map_err(|_| blob_io_failure(ErrorKind::Other, ids))?;
        let suffix: String = suffix.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut name = target.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".stage-{suffix}"));
        let path = folder.join(name);
        let file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .map_err(|error| blob_error_from_io(error, ids))?;
        let stage = Stage {
            path,
            target,
            folder,
            blob_id,
        };
        Ok((stage, file))
    }

    /// Blocking. The staged file becomes the blob file in one rename, and the folder entry is made durable before
    /// the caller reports the install.
    pub fn install(&self) -> io::Result<()> {
        fs::rename(&self.path, &self.target)?;
        sync_folder(&self.folder)
    }

    /// The guard that removes the staged file unless the offer installed it.
    pub fn cleanup(&self) -> StageCleanup {
        StageCleanup {
            path: self.path.clone(),
            blob_id: self.blob_id,
            armed: true,
        }
    }
}

/// Removes the staged file when dropped armed: an offer that installed nothing, also one that failed or was cancelled
/// mid-transfer (its future dropped). Best effort: a failure is logged and the name stays a staging name that nothing
/// reads. A crash leaves the file; it is never read as the blob.
pub(super) struct StageCleanup {
    path: PathBuf,
    blob_id: Uuid,
    armed: bool,
}

impl StageCleanup {
    /// After the install: the staged name no longer exists.
    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StageCleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                let cause = io_fault(&error, blob_ids(self.blob_id));
                log_error!("staged blob file not removed", err = &*cause);
            }
        }
    }
}

/// Writes `body` into the staging file and syncs it. A body that is longer or shorter than `expected` is
/// `SizeMismatch`; a body that fails is `Io`. Reading stops at the first byte past `expected`.
pub(super) async fn receive(
    file: File,
    mut body: ByteStream,
    expected: u64,
    blob_id: Uuid,
) -> Result<File, BlobError> {
    let ids = blob_ids(blob_id);
    let mut file = file;
    let mut pending: Vec<u8> = Vec::new();
    let mut received: u64 = 0;
    while let Some(item) = poll_fn(|cx| body.as_mut().poll_next(cx)).await {
        let piece = item.map_err(|error| stream_failure(error, ids))?;
        received += piece.len() as u64;
        if received > expected {
            return Err(BlobError::SizeMismatch);
        }
        pending.extend_from_slice(&piece);
        if pending.len() >= FLUSH_AT {
            file = write(file, std::mem::take(&mut pending), false, ids).await?;
        }
    }
    if received != expected {
        return Err(BlobError::SizeMismatch);
    }
    write(file, pending, true, ids).await
}

async fn write(file: File, bytes: Vec<u8>, sync: bool, ids: BlobIds) -> Result<File, BlobError> {
    let mut file = file;
    tokio::task::spawn_blocking(move || {
        file.write_all(&bytes)?;
        if sync {
            file.sync_all()?;
        }
        Ok::<_, io::Error>(file)
    })
    .await
    .map_err(|_| blob_io_failure(ErrorKind::Other, ids))?
    .map_err(|error| blob_error_from_io(error, ids))
}

fn stream_failure(error: StreamError, ids: BlobIds) -> BlobError {
    match error {
        StreamError::Source(fault) => BlobError::Io(fault),
        StreamError::Corrupt => blob_io_failure(ErrorKind::InvalidData, ids),
    }
}
