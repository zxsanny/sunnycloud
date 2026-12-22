//! The stored form of a file that exists only on lent computers, for a data server (AZ-4749): every chunk is verified here
//! first, so a wrong copy never leaves this server.

use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use contracts::{BlobError, BlobRef, ByteRange, ByteStream, LentReader, StreamError};
use futures_core::Stream;
use tokio::sync::{Semaphore, mpsc};
use zeroize::Zeroize;

use super::check::layout_of;
use crate::header::HEADER_LEN;
use crate::keyring::MasterKeyring;
use crate::layout::{BlobLayout, SEALED_CHUNK_LEN};
use crate::reader::file::OpenedBlob;
use crate::reader::lent::{LentFile, LentPieces};

/// Verified chunks that wait for the data server.
const CHUNKS_AHEAD: usize = 4;

type Item = Result<Bytes, StreamError>;

struct Relayed(mpsc::Receiver<Item>);

impl Stream for Relayed {
    type Item = Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Item>> {
        self.0.poll_recv(cx)
    }
}

pub(super) async fn open(
    (lent, turns): (Arc<dyn LentReader>, Arc<Semaphore>),
    keyring: &MasterKeyring,
    blob: &BlobRef,
    range: Option<ByteRange>,
) -> Result<ByteStream, BlobError> {
    let layout = layout_of(blob)?;
    let wanted = match range {
        None => 0..layout.file_len(),
        Some(ByteRange { start, end }) if start <= end && end < layout.file_len() => start..end + 1,
        Some(_) => return Err(BlobError::RangeNotSatisfiable),
    };
    let (first_chunk, last_chunk) = (chunk_at(wanted.start), chunk_at(wanted.end - 1));
    let file = LentFile {
        lent,
        blob_id: blob.blob_id,
        layout,
        last_chunk,
    };
    let key_material = (blob.wrapped_key.as_slice(), blob.master_key_id);
    let (cipher, pieces) =
        LentPieces::open((file, turns), keyring, key_material, first_chunk).await?;
    let opened = OpenedBlob::from_lent(cipher, pieces, Arc::default(), blob.blob_id, layout);
    // Held for the whole transfer, which keeps its thread.
    let turn = opened.turn().await;
    let (sender, receiver) = mpsc::channel(CHUNKS_AHEAD);
    // Ends with the receiver, or with the last chunk; a lost task cuts the body, which the data server notices.
    tokio::task::spawn_blocking(move || {
        send(&opened, layout, first_chunk..=last_chunk, wanted, &sender);
        drop(turn);
    });
    Ok(Box::pin(Relayed(receiver)))
}

/// The chunk that holds the stored byte `at`; the header counts to the first one.
fn chunk_at(at: u64) -> u64 {
    at.saturating_sub(HEADER_LEN as u64) / SEALED_CHUNK_LEN
}

fn send(
    opened: &OpenedBlob,
    layout: BlobLayout,
    chunks: std::ops::RangeInclusive<u64>,
    wanted: Range<u64>,
    sender: &mpsc::Sender<Item>,
) {
    if wanted.start < HEADER_LEN as u64 {
        match opened.header_bytes() {
            Ok(header) => {
                let part = part_of(Bytes::copy_from_slice(&header), 0, &wanted);
                if sender.blocking_send(Ok(part)).is_err() {
                    return;
                }
            }
            Err(error) => {
                drop(sender.blocking_send(Err(crate::reader::stream_error(error))));
                return;
            }
        }
    }
    for index in chunks {
        let mut sealed = Bytes::new();
        let read = opened.read_chunk_with(index, |bytes| sealed = Bytes::copy_from_slice(bytes));
        let item = match (read, layout.chunk_offset(index)) {
            (Ok(mut plain), Some(offset)) => {
                plain.zeroize();
                Ok(part_of(sealed, offset, &wanted))
            }
            (Ok(_), None) => Err(crate::reader::stream_error(BlobError::OutOfRange)),
            (Err(error), _) => Err(crate::reader::stream_error(error)),
        };
        let failed = item.is_err();
        if matches!(&item, Ok(part) if part.is_empty()) {
            continue;
        }
        if sender.blocking_send(item).is_err() || failed {
            return;
        }
    }
}

/// What of `bytes`, which lie at `offset` in the file, is wanted.
fn part_of(bytes: Bytes, offset: u64, wanted: &Range<u64>) -> Bytes {
    let len = bytes.len() as u64;
    let start = wanted.start.saturating_sub(offset).min(len);
    let end = wanted.end.saturating_sub(offset).clamp(start, len);
    // Both are at most the length of `bytes`.
    bytes.slice(start as usize..end as usize)
}
