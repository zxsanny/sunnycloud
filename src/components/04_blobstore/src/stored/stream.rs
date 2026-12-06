//! The stored bytes of one file as a stream, read from a file opened once, so a candidate installed meanwhile (a new
//! inode under the same name) never mixes into a stream that already started.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use contracts::StreamError;
use futures_core::Stream;
use tokio::io::{AsyncRead, ReadBuf};
use uuid::Uuid;

use crate::error::blob_io_failure;
use crate::reader::file::blob_ids;

/// The largest piece one poll yields.
const PIECE: usize = 256 * 1024;

pub(super) struct StoredStream {
    file: tokio::fs::File,
    buffer: Vec<u8>,
    remaining: u64,
    blob_id: Uuid,
}

impl StoredStream {
    /// `file` is positioned at the first byte to yield; `len` bytes are owed.
    pub fn new(file: std::fs::File, len: u64, blob_id: Uuid) -> Self {
        StoredStream {
            file: tokio::fs::File::from_std(file),
            buffer: Vec::new(),
            remaining: len,
            blob_id,
        }
    }

    fn failure(&mut self, kind: io::ErrorKind) -> StreamError {
        self.remaining = 0;
        match blob_io_failure(kind, blob_ids(self.blob_id)) {
            contracts::BlobError::Io(fault) => StreamError::Source(fault),
            other => StreamError::Source(Box::new(other)),
        }
    }
}

impl Stream for StoredStream {
    type Item = Result<Bytes, StreamError>;

    /// A file that ends before the owed bytes are paid (cut meanwhile) is an error item, never a normal end.
    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.remaining == 0 {
            return Poll::Ready(None);
        }
        let want = usize::try_from(this.remaining).map_or(PIECE, |left| left.min(PIECE));
        this.buffer.resize(want, 0);
        let mut read = ReadBuf::new(&mut this.buffer);
        match Pin::new(&mut this.file).poll_read(cx, &mut read) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(error)) => Poll::Ready(Some(Err(this.failure(error.kind())))),
            Poll::Ready(Ok(())) => {
                let filled = read.filled().len();
                if filled == 0 {
                    return Poll::Ready(Some(Err(this.failure(io::ErrorKind::UnexpectedEof))));
                }
                this.remaining -= filled as u64;
                Poll::Ready(Some(Ok(Bytes::copy_from_slice(&this.buffer[..filled]))))
            }
        }
    }
}
