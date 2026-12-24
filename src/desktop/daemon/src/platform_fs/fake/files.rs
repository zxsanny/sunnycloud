use std::io;

use bytes::Bytes;
use sync_core::{FileIdentity, FileSource};

use super::{FakeFs, stat_of};
use crate::platform_fs::{FileStat, TempFile};

pub struct FakeTemp {
    pub(super) fs: FakeFs,
    pub(super) path: String,
    pub(super) name: String,
}

pub struct FakeSource {
    pub(super) data: Vec<u8>,
    pub(super) mtime_ns: i64,
}

/// What kind of disk it is.
impl FakeFs {
    /// Nothing can be created, or synced to the disk.
    pub fn set_read_only(&self) {
        self.state().read_only = true;
    }

    pub fn set_network(&self, network: bool) {
        self.state().network = network;
    }
}

impl TempFile for FakeTemp {
    fn name(&self) -> &str {
        &self.name
    }

    fn write_all_at(&self, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let mut st = self.fs.state();
        let file = st
            .files
            .get_mut(&self.path)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let end = offset as usize + bytes.len();
        if file.data.len() < end {
            file.data.resize(end, 0);
        }
        file.data[offset as usize..end].copy_from_slice(bytes);
        Ok(())
    }

    fn seal(&self, mtime_ns: Option<i64>) -> io::Result<FileStat> {
        let mut st = self.fs.state();
        if st.read_only {
            return Err(io::ErrorKind::ReadOnlyFilesystem.into());
        }
        let file = st
            .files
            .get_mut(&self.path)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if let Some(mtime_ns) = mtime_ns {
            file.mtime_ns = mtime_ns;
        }
        Ok(stat_of(file))
    }
}

impl FileSource for FakeSource {
    fn len(&self) -> io::Result<u64> {
        Ok(self.data.len() as u64)
    }

    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        let start = (offset as usize).min(self.data.len());
        let end = (start + len as usize).min(self.data.len());
        Ok(Bytes::copy_from_slice(&self.data[start..end]))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        Ok(FileIdentity {
            size: self.data.len() as u64,
            mtime_ns: self.mtime_ns,
        })
    }
}
