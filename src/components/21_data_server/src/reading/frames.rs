//! The frames of the reading connection, both ends. A request is 32 bytes: id, blob, offset, length. An answer is the id, a
//! kind and, for [`DATA`], the next bytes of the range; [`NOT_HELD`] ends the request without them.

use bytes::{BufMut, Bytes, BytesMut};
use contracts::MAX_LENT_PIECE;
use uuid::Uuid;

const REQUEST_LEN: usize = 32;
const HEAD_LEN: usize = 5;
const DATA: u8 = 0;
const NOT_HELD: u8 = 1;

/// The most file bytes of one answer frame.
pub(crate) const PART: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadRequest {
    pub id: u32,
    pub blob_id: Uuid,
    pub offset: u64,
    pub len: u32,
}

impl ReadRequest {
    pub fn encode(&self) -> Bytes {
        let mut frame = BytesMut::with_capacity(REQUEST_LEN);
        frame.put_u32(self.id);
        frame.put_slice(self.blob_id.as_bytes());
        frame.put_u64(self.offset);
        frame.put_u32(self.len);
        frame.freeze()
    }

    /// `None` for anything that is not a request for 1 to [`MAX_LENT_PIECE`] bytes.
    pub fn decode(frame: &[u8]) -> Option<ReadRequest> {
        if frame.len() != REQUEST_LEN {
            return None;
        }
        let request = ReadRequest {
            id: u32::from_be_bytes(frame.get(0..4)?.try_into().ok()?),
            blob_id: Uuid::from_slice(frame.get(4..20)?).ok()?,
            offset: u64::from_be_bytes(frame.get(20..28)?.try_into().ok()?),
            len: u32::from_be_bytes(frame.get(28..32)?.try_into().ok()?),
        };
        (1..=MAX_LENT_PIECE)
            .contains(&request.len)
            .then_some(request)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Part(Bytes),
    NotHeld,
}

/// `None` for a frame without a head, of an unknown kind, or without the bytes its kind has.
pub(super) fn decode_answer(frame: &Bytes) -> Option<(u32, Answer)> {
    let id = u32::from_be_bytes(frame.get(0..4)?.try_into().ok()?);
    let body = frame.len() - HEAD_LEN.min(frame.len());
    match (*frame.get(4)?, body) {
        (DATA, 1..) => Some((id, Answer::Part(frame.slice(HEAD_LEN..)))),
        (NOT_HELD, 0) => Some((id, Answer::NotHeld)),
        _ => None,
    }
}

fn head(id: u32, kind: u8, room: usize) -> BytesMut {
    let mut frame = BytesMut::with_capacity(HEAD_LEN + room);
    frame.put_u32(id);
    frame.put_u8(kind);
    frame
}

pub(crate) fn part(id: u32, bytes: &[u8]) -> Bytes {
    let mut frame = head(id, DATA, bytes.len());
    frame.put_slice(bytes);
    frame.freeze()
}

pub(crate) fn not_held(id: u32) -> Bytes {
    head(id, NOT_HELD, 0).freeze()
}
