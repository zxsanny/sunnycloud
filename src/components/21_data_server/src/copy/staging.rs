//! The staging folder of one data server: the received bytes of files not yet installed, one file per blob id
//! (`<id>.part`), so a cut transfer resumes from its length, also after a restart (D22). The folder is owner-only
//! (0700), each file 0600. Bytes are appended range by range and synced before the length counts; nothing here is
//! read as a held copy: only 04's `offer` installs a file. Every call is blocking and runs on the blocking pool.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use contracts::{ByteStream, StreamError};
use futures_core::Stream;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::owner_files;

/// The offer reads the staged file in pieces of this size.
const READ_PIECE: usize = 1 << 20;

#[derive(Clone)]
pub(super) struct Staging {
    folder: PathBuf,
}

impl Staging {
    /// The folder of `data_server_id` under `root`; nothing is created yet.
    pub fn new(root: &Path, data_server_id: Uuid) -> Self {
        Staging {
            folder: root.join(data_server_id.to_string()),
        }
    }

    pub fn create(&self) -> io::Result<()> {
        owner_files::create_folder(&self.folder)
    }

    fn path(&self, blob_id: Uuid) -> PathBuf {
        self.folder.join(format!("{blob_id}.part"))
    }

    /// Bytes received so far; 0 when nothing is staged.
    pub fn len(&self, blob_id: Uuid) -> io::Result<u64> {
        match fs::metadata(self.path(blob_id)) {
            Ok(meta) => Ok(meta.len()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    /// Writes `bytes` at `offset` (the length received so far), drops anything after them and syncs; returns the new
    /// length.
    pub fn append(&self, blob_id: Uuid, offset: u64, bytes: &[u8]) -> io::Result<u64> {
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(self.path(blob_id))?;
        file.set_len(offset)?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)?;
        file.sync_data()?;
        Ok(offset + bytes.len() as u64)
    }

    /// Removes the staged bytes of `blob_id`; an absent file is not an error.
    pub fn remove(&self, blob_id: Uuid) -> io::Result<()> {
        owner_files::remove(&self.folder, &format!("{blob_id}.part"))
    }

    /// The staged file as a body for 04's `offer`, read on a blocking thread.
    pub fn body(&self, blob_id: Uuid) -> io::Result<ByteStream> {
        let file = File::open(self.path(blob_id))?;
        let (sender, receiver) = mpsc::channel(2);
        tokio::task::spawn_blocking(move || read_pieces(file, &sender));
        Ok(Box::pin(Pieces(receiver)))
    }
}

/// Sends the file in pieces until it ends, fails, or the body is dropped.
fn read_pieces(mut file: File, sender: &mpsc::Sender<Result<Bytes, StreamError>>) {
    loop {
        let mut piece = vec![0_u8; READ_PIECE];
        let item = match file.read(&mut piece) {
            Ok(0) => return,
            Ok(read) => {
                piece.truncate(read);
                Ok(Bytes::from(piece))
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => Err(StreamError::Source(Box::new(error))),
        };
        let failed = item.is_err();
        if sender.blocking_send(item).is_err() || failed {
            return;
        }
    }
}

struct Pieces(mpsc::Receiver<Result<Bytes, StreamError>>);

impl Stream for Pieces {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().0.poll_recv(cx)
    }
}
