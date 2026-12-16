//! The vault's working files: the encrypted form of a file between the phone and the server. Readable content is never
//! written here. A file goes with its last owner; what a killed app left behind goes at the next start.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use bytes::Bytes;
use sc_clock::SystemClock;
use sync_core::{DownloadSink, FileIdentity, FileSource};
use tracing::warn;

pub(crate) struct Scratch {
    directory: PathBuf,
}

impl Scratch {
    pub(crate) fn new(directory: &Path) -> Self {
        let directory = directory.join("working");
        if let Err(error) = fs::remove_dir_all(&directory)
            && error.kind() != io::ErrorKind::NotFound
        {
            warn!(%error, "old working files of the vault could not be removed");
        }
        Self { directory }
    }

    pub(crate) fn file(&self) -> io::Result<ScratchFile> {
        fs::create_dir_all(&self.directory)?;
        let path = self
            .directory
            .join(sc_ids::new_id(&SystemClock::new()).to_string());
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(ScratchFile { path, file })
    }
}

pub(crate) struct ScratchFile {
    path: PathBuf,
    file: File,
}

impl ScratchFile {
    pub(crate) fn write_at(&self, bytes: &[u8], offset: u64) -> io::Result<()> {
        self.file.write_all_at(bytes, offset)
    }

    /// `len` bytes, or fewer at the end of the file.
    pub(crate) fn read(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; len];
        let mut filled = 0;
        while filled < len {
            let at = offset + filled as u64;
            match self.file.read_at(&mut bytes[filled..], at)? {
                0 => break,
                read => filled += read,
            }
        }
        bytes.truncate(filled);
        Ok(bytes)
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path) {
            warn!(%error, "a working file of the vault could not be removed");
        }
    }
}

impl FileSource for ScratchFile {
    fn len(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        Ok(Bytes::from(self.read(offset, len as usize)?))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        let metadata = self.file.metadata()?;
        let changed = metadata.modified()?.duration_since(UNIX_EPOCH);
        let nanos = changed.map_or(0, |since| since.as_nanos());
        Ok(FileIdentity {
            size: metadata.len(),
            mtime_ns: i64::try_from(nanos).unwrap_or(i64::MAX),
        })
    }
}

impl DownloadSink for ScratchFile {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> io::Result<()> {
        self.write_at(&bytes, offset)
    }

    fn finish(&self, _verified: bool) -> io::Result<()> {
        Ok(())
    }
}
