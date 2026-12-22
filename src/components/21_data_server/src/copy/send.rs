//! The sender's side of a repair offer, the same for a data server and a lent computer: one verified copy in pieces.

use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use contracts::{ByteRange, ByteStream, PieceOutcome, RepairOutcome, StreamError, async_trait};
use futures_core::Stream;

use super::link::LinkError;
use crate::fault;

/// Consecutive pieces the main server may answer without taking a byte before the offer is given up for this pass.
const MAX_STALLED: u8 = 3;

/// One verified copy, and the way its pieces reach the main server.
#[async_trait]
pub(crate) trait Offering: Sync {
    /// The bytes of the copy in `range`; `None` when it is gone.
    async fn open(&self, range: ByteRange) -> Result<Option<ByteStream>, LinkError>;
    async fn piece(&self, offset: u64, body: ByteStream) -> Result<PieceOutcome, LinkError>;
}

/// Sends the copy as pieces of at most `piece_size`. The first call carries no bytes: the main server checks the file
/// needs repair and says how much of an earlier offer it still holds, so an offer cut before resumes where it stopped
/// and an ineligible file costs no transfer. Each answer names the length the main server holds, and the next piece
/// starts there; when it holds every byte (a decision that failed before kept them), the next piece is empty, at the
/// end, and asks for the decision again. `None`: the copy is gone.
pub(crate) async fn send(
    copy: &dyn Offering,
    stored_len: u64,
    piece_size: u64,
) -> Result<Option<RepairOutcome>, LinkError> {
    let mut offset = 0_u64;
    let mut probing = true;
    let mut stalled = 0_u8;
    loop {
        // At the end, an empty piece asks for the decision on what the main server holds whole.
        let body: ByteStream = if probing || offset == stored_len {
            Box::pin(NoBytes)
        } else {
            let end = offset.saturating_add(piece_size).min(stored_len) - 1;
            let range = ByteRange { start: offset, end };
            match copy.open(range).await? {
                Some(body) => body,
                None => return Ok(None),
            }
        };
        match copy.piece(offset, body).await? {
            PieceOutcome::Finished(outcome) => return Ok(Some(outcome)),
            PieceOutcome::Staged { received } => {
                if received > stored_len {
                    return Err(unexpected("repair offer answered past its end"));
                }
                // A piece that moved nothing means another sender holds the offer; give up until the next pass.
                stalled = if !probing && received <= offset {
                    stalled + 1
                } else {
                    0
                };
                if stalled >= MAX_STALLED {
                    return Err(unexpected("repair offer not moving"));
                }
                offset = received;
                probing = false;
            }
        }
    }
}

fn unexpected(what: &'static str) -> LinkError {
    LinkError::Unexpected(fault::event(what, None))
}

struct NoBytes;

impl Stream for NoBytes {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(None)
    }
}
