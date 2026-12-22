//! A copy the main server asked back, as [`send`](crate::copy::send::send) offers it.

use std::sync::Arc;

use contracts::{ByteRange, ByteStream, LentFile, PieceOutcome, StreamError, async_trait};
use futures_util::stream;

use super::link::LenderLink;
use super::store::LentStore;
use crate::copy::LinkError;
use crate::copy::send::Offering;
use crate::fault;

/// Small enough for a slow home connection to send within the link's time limit of 60 s.
pub(super) const PIECE: u64 = 4 << 20;

/// The body is read from the disk in pieces of this size.
const READ_PIECE: u64 = 1 << 20;

pub(super) struct AskedBack {
    pub link: Arc<dyn LenderLink>,
    pub store: Arc<LentStore>,
    pub file: LentFile,
}

#[async_trait]
impl Offering for AskedBack {
    async fn open(&self, range: ByteRange) -> Result<Option<ByteStream>, LinkError> {
        let (id, end) = (self.file.blob_id, range.end + 1);
        let store = Arc::clone(&self.store);
        Ok(Some(Box::pin(stream::try_unfold(range.start, move |at| {
            let store = Arc::clone(&store);
            async move {
                if at >= end {
                    return Ok(None);
                }
                let len = READ_PIECE.min(end - at);
                let read = tokio::task::spawn_blocking(move || store.read_at(id, at, len));
                let bytes = read.await.map_err(not_read)?.map_err(not_read)?;
                Ok(Some((bytes.into(), at + len)))
            }
        }))))
    }

    async fn piece(&self, offset: u64, body: ByteStream) -> Result<PieceOutcome, LinkError> {
        self.link.offer(self.file, offset, body).await
    }
}

fn not_read<E: std::error::Error + Send + Sync + 'static>(error: E) -> StreamError {
    StreamError::Source(fault::caused("copy not read", None, error))
}
