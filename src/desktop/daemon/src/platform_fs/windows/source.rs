use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;
use std::os::windows::io::AsHandle;

use bytes::Bytes;
use sync_core::{FileIdentity, FileSource};

use super::super::{FileStat, FsError, RelPath, TempFile, set_time};
use super::nt;

/// A file opened by `open_for_read`; sync-core hashes and uploads from it.
#[derive(Debug)]
pub struct WindowsSource {
    file: File,
}

impl WindowsSource {
    pub(super) fn new(file: File) -> Self {
        Self { file }
    }
}

impl FileSource for WindowsSource {
    fn len(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        let mut buf = vec![0u8; len as usize];
        let mut filled = 0;
        while filled < buf.len() {
            let n = self
                .file
                .seek_read(&mut buf[filled..], offset + filled as u64)?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        buf.truncate(filled);
        Ok(Bytes::from(buf))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        let info = nt::info(self.file.as_handle()).map_err(into_io)?;
        Ok(FileIdentity {
            size: info.size,
            mtime_ns: info.mtime_ns,
        })
    }
}

fn into_io(e: FsError) -> io::Error {
    match e {
        FsError::Io(e) => e,
        other => io::Error::other(other),
    }
}

#[derive(Debug)]
pub struct WindowsTemp {
    pub(super) file: File,
    pub(super) dir: RelPath,
    pub(super) name: String,
}

impl TempFile for WindowsTemp {
    fn name(&self) -> &str {
        &self.name
    }

    fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let mut written = 0;
        while written < bytes.len() {
            let n = self
                .file
                .seek_write(&bytes[written..], offset + written as u64)?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            written += n;
        }
        Ok(())
    }

    fn seal(&self, mtime_ns: Option<i64>) -> io::Result<FileStat> {
        set_time(&self.file, mtime_ns);
        self.file.sync_all()?;
        Ok(nt::info(self.file.as_handle()).map_err(into_io)?.stat())
    }
}
