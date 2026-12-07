//! The data server's side of the wire for the copy tests: a link that serves the real main server's `CopySource`
//! and `RepairIntake` (04 volume, PostgreSQL rows) with failures the test turns on, and a space gauge over the data
//! server's real volume with a free figure the test sets.

use std::collections::VecDeque;
use std::fs;
use std::future::poll_fn;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use bytes::Bytes;
use contracts::{
    ByteRange, ByteStream, CopySource, CopySourceError, Fault, Holder, PieceOutcome, RepairIntake,
    RepairIntakeError, RepairOutcome, RepairPage, StreamError, VolumeUsage, WantedPage,
    async_trait,
};
use futures_core::Stream;
use sunnycloud_data_server::{CopyLink, LinkError, MainCopySource, MainRepairIntake, SpaceGauge};
use uuid::Uuid;

/// A machine that is down, refuses this data server, or fails in an unexpected way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Down {
    Unreachable,
    Refused,
    Broken,
}

impl Down {
    fn error(self) -> LinkError {
        match self {
            Down::Unreachable => LinkError::Unreachable,
            Down::Refused => LinkError::Refused,
            Down::Broken => LinkError::Unexpected("holder failed".into()),
        }
    }
}

#[derive(Default)]
pub struct LinkState {
    /// The main server's wanted list, repair needs and repair intake fail this way.
    pub main_down: Option<Down>,
    /// Holders that fail every range request this way.
    pub holder_down: Vec<(Holder, Down)>,
    /// Holders the link can reach besides the main server.
    pub reachable: Vec<Holder>,
    /// When set, every wanted item lists these holders instead of the main server's answer.
    pub listed: Option<Vec<Holder>>,
    /// The next range served stops after this many bytes with a failure.
    pub cut_next_after: Option<usize>,
    /// The next range served has one byte changed.
    pub corrupt_next: bool,
    pub wanted_calls: u32,
    /// Every range asked for, in order.
    pub ranges: Vec<(Holder, Uuid, ByteRange)>,
    /// Every repair piece sent, in order: blob id, offset and length of the body.
    pub pieces: Vec<(Uuid, u64, usize)>,
    /// The next piece with bytes arrives at the main server cut after this many bytes, and the sender sees the
    /// connection lost.
    pub cut_piece_after: Option<usize>,
    /// The next opening empty piece is answered with this staged length by the link itself, as a main server that
    /// does not decide on the opening piece answers it.
    pub probe_answered_staged: Option<u64>,
}

/// The link of the data server `data_server_id`, served by the real main server source.
pub struct FakeLink {
    source: Arc<MainCopySource>,
    intake: Arc<MainRepairIntake>,
    data_server_id: Uuid,
    state: Mutex<LinkState>,
}

impl FakeLink {
    pub fn new(
        source: Arc<MainCopySource>,
        intake: Arc<MainRepairIntake>,
        data_server_id: Uuid,
    ) -> Arc<Self> {
        Arc::new(FakeLink {
            source,
            intake,
            data_server_id,
            state: Mutex::new(LinkState::default()),
        })
    }

    fn main_down(&self) -> Result<(), LinkError> {
        match self.state().main_down {
            Some(down) => Err(down.error()),
            None => Ok(()),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, LinkState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The blob ids of every range asked for, in order, without repeats.
    pub fn fetched_ids(&self) -> Vec<Uuid> {
        let mut ids = Vec::new();
        for (_, id, _) in &self.state().ranges {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        ids
    }

    pub fn clear_ranges(&self) {
        self.state().ranges.clear();
    }
}

#[async_trait]
impl CopyLink for FakeLink {
    async fn wanted(&self, after: Option<Uuid>, limit: u32) -> Result<WantedPage, LinkError> {
        let (down, listed) = {
            let mut state = self.state();
            state.wanted_calls += 1;
            (state.main_down, state.listed.clone())
        };
        if let Some(down) = down {
            return Err(down.error());
        }
        let mut page = self
            .source
            .wanted(self.data_server_id, after, limit)
            .await
            .map_err(source_error)?;
        if let Some(listed) = listed {
            for item in &mut page.items {
                item.holders = listed.clone();
            }
        }
        Ok(page)
    }

    async fn open_range(
        &self,
        holder: Holder,
        blob_id: Uuid,
        range: ByteRange,
    ) -> Result<ByteStream, LinkError> {
        let (down, cut, corrupt) = {
            let mut state = self.state();
            state.ranges.push((holder, blob_id, range));
            if holder != Holder::Main && !state.reachable.contains(&holder) {
                return Err(LinkError::UnknownHolder);
            }
            let down = state
                .holder_down
                .iter()
                .find(|(listed, _)| *listed == holder)
                .map(|(_, down)| *down);
            if down.is_some() {
                (down, None, false)
            } else {
                (
                    None,
                    state.cut_next_after.take(),
                    std::mem::take(&mut state.corrupt_next),
                )
            }
        };
        if let Some(down) = down {
            return Err(down.error());
        }
        let body = self
            .source
            .open_stored(self.data_server_id, blob_id, Some(range))
            .await
            .map_err(source_error)?;
        let mut bytes = read_all(body).await;
        let middle = bytes.len() / 2;
        if corrupt && let Some(byte) = bytes.get_mut(middle) {
            *byte ^= 0x5A;
        }
        let mut pieces: VecDeque<Result<Bytes, StreamError>> = VecDeque::new();
        match cut {
            Some(after) => {
                pieces.push_back(Ok(Bytes::copy_from_slice(&bytes[..after.min(bytes.len())])));
                pieces.push_back(Err(StreamError::Source("link lost".into())));
            }
            None => {
                for piece in bytes.chunks(10_000) {
                    pieces.push_back(Ok(Bytes::copy_from_slice(piece)));
                }
            }
        }
        Ok(Box::pin(Pieces(pieces)))
    }

    async fn repair_needs(&self, after: Option<Uuid>, limit: u32) -> Result<RepairPage, LinkError> {
        self.main_down()?;
        self.source
            .needs_repair(self.data_server_id, after, limit)
            .await
            .map_err(source_error)
    }

    async fn offer_repair_piece(
        &self,
        blob_id: Uuid,
        stored_len: u64,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, LinkError> {
        self.main_down()?;
        let mut bytes = read_all(body).await;
        let cut = {
            let mut state = self.state();
            state.pieces.push((blob_id, offset, bytes.len()));
            if offset == 0
                && bytes.is_empty()
                && let Some(received) = state.probe_answered_staged.take()
            {
                return Ok(PieceOutcome::Staged { received });
            }
            if bytes.is_empty() {
                None
            } else {
                state.cut_piece_after.take()
            }
        };
        let mut pieces: VecDeque<Result<Bytes, StreamError>> = VecDeque::new();
        if let Some(after) = cut {
            bytes.truncate(after);
            pieces.push_back(Ok(Bytes::from(bytes)));
            pieces.push_back(Err(StreamError::Source("link lost".into())));
        } else {
            pieces.push_back(Ok(Bytes::from(bytes)));
        }
        let outcome = self
            .intake
            .offer_piece(
                self.data_server_id,
                blob_id,
                stored_len,
                offset,
                Box::pin(Pieces(pieces)),
            )
            .await
            .map_err(|error| match error {
                RepairIntakeError::NotEligible => LinkError::NotEligible,
                RepairIntakeError::Unexpected(fault) => LinkError::Unexpected(fault),
            });
        if cut.is_some() {
            return Err(LinkError::Unreachable);
        }
        outcome
    }
}

/// Offers `bytes` straight to `intake` in pieces of `piece` bytes, as a link would, following the main server's
/// answers; the decision, or the error of the first piece the main server refuses.
pub async fn offer_all(
    intake: &MainRepairIntake,
    data_server_id: Uuid,
    blob_id: Uuid,
    bytes: &[u8],
    piece: usize,
) -> Result<RepairOutcome, RepairIntakeError> {
    let mut offset = 0_usize;
    for _ in 0..1_000 {
        let end = (offset + piece).min(bytes.len());
        let answer = intake
            .offer_piece(
                data_server_id,
                blob_id,
                bytes.len() as u64,
                offset as u64,
                body(&bytes[offset..end]),
            )
            .await?;
        match answer {
            PieceOutcome::Finished(outcome) => return Ok(outcome),
            PieceOutcome::Staged { received } => offset = received as usize,
        }
    }
    panic!("the offer never ended");
}

fn source_error(error: CopySourceError) -> LinkError {
    match error {
        CopySourceError::NotAvailable => LinkError::NotAvailable,
        CopySourceError::RangeNotSatisfiable => LinkError::RangeNotSatisfiable,
        CopySourceError::Unexpected(fault) => LinkError::Unexpected(fault),
    }
}

struct Pieces(VecDeque<Result<Bytes, StreamError>>);

impl Stream for Pieces {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.get_mut().0.pop_front())
    }
}

pub fn body(bytes: &[u8]) -> ByteStream {
    let pieces = bytes
        .chunks(100_000)
        .map(|piece| Ok(Bytes::copy_from_slice(piece)))
        .collect();
    Box::pin(Pieces(pieces))
}

/// Every byte of a stream that must not fail.
pub async fn read_all(mut body: ByteStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    while let Some(piece) = poll_fn(|cx| body.as_mut().poll_next(cx)).await {
        bytes.extend_from_slice(&piece.expect("stream piece"));
    }
    bytes
}

/// Held bytes: every file under the data server's volume. Free bytes: what the test sets.
pub struct TestGauge {
    volume: PathBuf,
    pub free: AtomicU64,
}

impl TestGauge {
    pub fn new(volume: &Path) -> Arc<Self> {
        Arc::new(TestGauge {
            volume: volume.to_path_buf(),
            free: AtomicU64::new(1 << 40),
        })
    }

    pub fn held(&self) -> u64 {
        folder_bytes(&self.volume)
    }

    pub fn set_free(&self, free: u64) {
        self.free.store(free, Ordering::SeqCst);
    }
}

fn folder_bytes(folder: &Path) -> u64 {
    let mut total = 0;
    for entry in fs::read_dir(folder).expect("volume folder") {
        let entry = entry.expect("volume entry");
        let meta = entry.metadata().expect("volume entry metadata");
        total += if meta.is_dir() {
            folder_bytes(&entry.path())
        } else {
            meta.len()
        };
    }
    total
}

#[async_trait]
impl SpaceGauge for TestGauge {
    async fn usage(&self) -> Result<VolumeUsage, Fault> {
        Ok(VolumeUsage {
            held_bytes: self.held(),
            free_bytes: self.free.load(Ordering::SeqCst),
        })
    }
}
