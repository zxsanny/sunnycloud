//! The stored bytes of a file that exists only on lent computers (AZ-4749). They come in pieces of whole chunks, growing from
//! 1 to 4 MiB, one piece ahead of the reader. What a computer sends is not trusted: the caller verifies each chunk, and a
//! chunk that fails takes its computer out of this read and ends that copy's proof; the other computer is asked instead.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;
use contracts::{BlobError, LentReadError, LentReader, MAX_LENT_PIECE};
use sc_observability::log_warn;
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::chunk::ChunkCipher;
use crate::header::{HEADER_LEN, Header};
use crate::keyring::MasterKeyring;
use crate::layout::{BlobLayout, SEALED_CHUNK_LEN, TAG_LEN};

/// 1 MiB of file.
const FIRST_PIECE: u64 = 16;
/// The most whole chunks one read may carry.
const LARGEST_PIECE: u64 = MAX_LENT_PIECE as u64 / SEALED_CHUNK_LEN;

/// Which file, and how far the reader will go.
#[derive(Clone)]
pub(crate) struct LentFile {
    pub lent: Arc<dyn LentReader>,
    pub blob_id: Uuid,
    pub layout: BlobLayout,
    pub last_chunk: u64,
}

struct Piece {
    first: u64,
    chunks: u64,
    from: Uuid,
    bytes: Bytes,
}

impl Piece {
    fn holds(&self, index: u64) -> bool {
        (self.first..self.first + self.chunks).contains(&index)
    }
}

/// Why one computer could not open the file.
enum Failed {
    Unreachable,
    NotHeld,
    Wrong,
    Read(BlobError),
}

impl From<LentReadError> for Failed {
    fn from(error: LentReadError) -> Self {
        match error {
            LentReadError::Unreachable => Failed::Unreachable,
            LentReadError::NotHeld => Failed::NotHeld,
            LentReadError::Unexpected(fault) => Failed::Read(BlobError::Io(fault)),
        }
    }
}

impl LentFile {
    fn sealed_len(&self, index: u64) -> Result<u64, BlobError> {
        let plain = self.layout.plain_len(index).ok_or(BlobError::OutOfRange)?;
        Ok(plain + TAG_LEN)
    }

    /// Up to `chunks` chunks from `first`, never past the reader's last one.
    async fn piece(&self, from: Uuid, first: u64, chunks: u64) -> Result<Piece, Failed> {
        let last = self.last_chunk.min(first + chunks - 1);
        let offset = self.layout.chunk_offset(first);
        let offset = offset.ok_or(Failed::Read(BlobError::OutOfRange))?;
        let last_len = self.sealed_len(last).map_err(Failed::Read)?;
        let len = u32::try_from((last - first) * SEALED_CHUNK_LEN + last_len)
            .map_err(|_| Failed::Read(BlobError::OutOfRange))?;
        let bytes = self.lent.read(from, self.blob_id, offset, len).await?;
        if bytes.len() as u64 != u64::from(len) {
            return Err(Failed::Wrong);
        }
        Ok(Piece {
            first,
            chunks: last - first + 1,
            from,
            bytes,
        })
    }

    /// The header and the first piece of one computer. The header is right when the first chunk opens with it.
    async fn open_at(
        &self,
        from: Uuid,
        keyring: &MasterKeyring,
        key_material: (&[u8], i16),
        first_chunk: u64,
        chunks: u64,
    ) -> Result<(ChunkCipher, [u8; HEADER_LEN], Piece), Failed> {
        // Both are asked for at once, which saves a round trip.
        let piece = {
            let file = self.clone();
            tokio::spawn(async move { file.piece(from, first_chunk, chunks).await })
        };
        let bytes = self.lent.read(from, self.blob_id, 0, HEADER_LEN as u32);
        let bytes = bytes.await?;
        let piece = piece.await.map_err(|_| Failed::Unreachable)??;
        let header: [u8; HEADER_LEN] = bytes[..].try_into().map_err(|_| Failed::Wrong)?;
        let decoded = Header::decode(&header).map_err(|_| Failed::Wrong)?;
        let (wrapped_key, master_key_id) = key_material;
        let key = keyring
            .unwrap_data_key(self.blob_id, wrapped_key, master_key_id)
            .map_err(Failed::Read)?;
        let cipher = ChunkCipher::new(&key, decoded.nonce_prefix, self.blob_id);
        let mut first = self.chunk_of(&piece, first_chunk)?.to_vec();
        match cipher.open_chunk(&self.layout, first_chunk, &mut first) {
            Ok(()) => Ok((cipher, header, piece)),
            Err(BlobError::Corrupt) => Err(Failed::Wrong),
            Err(error) => Err(Failed::Read(error)),
        }
    }

    fn chunk_of(&self, piece: &Piece, index: u64) -> Result<Bytes, Failed> {
        let len = self.sealed_len(index).map_err(Failed::Read)?;
        let start = usize::try_from((index - piece.first) * SEALED_CHUNK_LEN);
        let len = usize::try_from(len);
        match (start, len) {
            (Ok(start), Ok(len)) if start + len <= piece.bytes.len() => {
                Ok(piece.bytes.slice(start..start + len))
            }
            _ => Err(Failed::Read(BlobError::OutOfRange)),
        }
    }

    /// The copy no longer counts. The read goes on whether or not that could be written down.
    async fn report_wrong(&self, from: Uuid) {
        log_warn!(
            "a lent computer does not have the right bytes; its copy no longer counts",
            err_code = "lent_copy_wrong"
        );
        if let Err(error) = self.lent.wrong_copy(from, self.blob_id).await {
            log_warn!(
                "a wrong copy was not recorded",
                err_code = "lent_copy_wrong_not_recorded",
                err = &error
            );
        }
    }

    /// One chunk straight from `from`: `false` when it is not there or not the file's, an error when the computer did not answer.
    pub async fn proves(
        &self,
        from: Uuid,
        keyring: &MasterKeyring,
        key_material: (&[u8], i16),
        index: u64,
    ) -> Result<bool, BlobError> {
        match self.open_at(from, keyring, key_material, index, 1).await {
            Ok(_) => Ok(true),
            Err(Failed::Wrong | Failed::NotHeld) => {
                self.report_wrong(from).await;
                Ok(false)
            }
            Err(Failed::Unreachable) => Err(BlobError::HoldersOffline),
            Err(Failed::Read(error)) => Err(error),
        }
    }
}

struct State {
    /// The first one is asked.
    holders: Vec<Uuid>,
    wrong: Vec<Uuid>,
    /// The list was read again since the last piece that arrived.
    asked_again: bool,
    chunks: u64,
    held: Option<Piece>,
    ahead: Option<(u64, JoinHandle<Result<Piece, Failed>>)>,
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some((_, task)) = &self.ahead {
            task.abort();
        }
    }
}

/// The pieces of one read. Its calls block, as reads of a file do; they run on the blocking pool.
pub(crate) struct LentPieces {
    file: LentFile,
    turns: Arc<Semaphore>,
    runtime: Handle,
    header: [u8; HEADER_LEN],
    state: Mutex<State>,
}

impl LentPieces {
    /// Opens the file at `first_chunk` from the first computer whose bytes verify.
    pub async fn open(
        (file, turns): (LentFile, Arc<Semaphore>),
        keyring: &MasterKeyring,
        key_material: (&[u8], i16),
        first_chunk: u64,
    ) -> Result<(ChunkCipher, Self), BlobError> {
        let mut holders = holders(&file).await?;
        let mut wrong = Vec::new();
        while let Some(from) = holders.first().copied() {
            let opened = file
                .open_at(from, keyring, key_material, first_chunk, FIRST_PIECE)
                .await;
            match opened {
                Ok((cipher, header, piece)) => {
                    let pieces = LentPieces {
                        file,
                        turns,
                        runtime: Handle::current(),
                        header,
                        state: Mutex::new(State {
                            holders,
                            wrong,
                            asked_again: false,
                            chunks: FIRST_PIECE * 2,
                            held: Some(piece),
                            ahead: None,
                        }),
                    };
                    return Ok((cipher, pieces));
                }
                Err(Failed::Unreachable | Failed::NotHeld) => {}
                Err(Failed::Wrong) => {
                    file.report_wrong(from).await;
                    wrong.push(from);
                }
                Err(Failed::Read(error)) => return Err(error),
            }
            holders.remove(0);
        }
        Err(BlobError::HoldersOffline)
    }

    /// One of the readers that may wait for a computer at a time.
    pub async fn turn(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.turns).acquire_owned().await.ok()
    }

    pub fn header(&self) -> [u8; HEADER_LEN] {
        self.header
    }

    /// The sealed bytes of chunk `index` and who sent them. Blocks for as long as a piece takes to arrive.
    pub fn chunk(&self, index: u64) -> Result<(Bytes, Uuid), BlobError> {
        let mut state = self.lock();
        if !state.held.as_ref().is_some_and(|held| held.holds(index)) {
            let piece = match state.ahead.take() {
                Some((first, task)) if first == index => self.arrived(&mut state, task),
                Some((_, task)) => {
                    task.abort();
                    None
                }
                None => None,
            };
            let piece = match piece {
                Some(piece) => piece,
                None => self.fetch(&mut state, index)?,
            };
            state.asked_again = false;
            state.chunks = LARGEST_PIECE.min(state.chunks * 2);
            state.held = Some(piece);
        }
        let Some(held) = &state.held else {
            return Err(BlobError::HoldersOffline);
        };
        let chunk = self
            .file
            .chunk_of(held, index)
            .map_err(|failed| match failed {
                Failed::Read(error) => error,
                Failed::Unreachable | Failed::NotHeld | Failed::Wrong => BlobError::HoldersOffline,
            })?;
        let (from, next) = (held.from, held.first + held.chunks);
        let past_half = index >= held.first + held.chunks / 2;
        if past_half && next <= self.file.last_chunk && state.ahead.is_none() {
            let (file, chunks) = (self.file.clone(), state.chunks);
            let task = self
                .runtime
                .spawn(async move { file.piece(from, next, chunks).await });
            state.ahead = Some((next, task));
        }
        Ok((chunk, from))
    }

    /// The last chunk of `from` did not verify: nothing more is taken from that computer.
    pub fn reject(&self, from: Uuid) {
        let mut state = self.lock();
        state.held = None;
        if let Some((_, task)) = state.ahead.take() {
            task.abort();
        }
        state.holders.retain(|holder| *holder != from);
        state.wrong.push(from);
        self.wait(self.file.report_wrong(from));
    }

    fn arrived(&self, state: &mut State, task: JoinHandle<Result<Piece, Failed>>) -> Option<Piece> {
        match self.wait(task) {
            Ok(Ok(piece)) => Some(piece),
            Ok(Err(_)) | Err(_) => {
                // Whoever was asked did not deliver; the next one is asked for the same piece.
                if !state.holders.is_empty() {
                    state.holders.remove(0);
                }
                None
            }
        }
    }

    fn fetch(&self, state: &mut State, index: u64) -> Result<Piece, BlobError> {
        loop {
            let Some(from) = state.holders.first().copied() else {
                if std::mem::replace(&mut state.asked_again, true) {
                    return Err(BlobError::HoldersOffline);
                }
                // A connection that was cut comes back within seconds.
                let mut again = self.wait(holders(&self.file))?;
                again.retain(|holder| !state.wrong.contains(holder));
                state.holders = again;
                continue;
            };
            match self.wait(self.file.piece(from, index, state.chunks)) {
                Ok(piece) => return Ok(piece),
                Err(Failed::Unreachable | Failed::NotHeld) => {}
                Err(Failed::Wrong) => {
                    self.wait(self.file.report_wrong(from));
                    state.wrong.push(from);
                }
                Err(Failed::Read(error)) => return Err(error),
            }
            state.holders.remove(0);
        }
    }

    fn wait<T>(&self, future: impl Future<Output = T>) -> T {
        self.runtime.block_on(future)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

async fn holders(file: &LentFile) -> Result<Vec<Uuid>, BlobError> {
    match file.lent.holders(file.blob_id).await {
        Ok(holders) => Ok(holders),
        Err(LentReadError::Unreachable | LentReadError::NotHeld) => Ok(Vec::new()),
        Err(LentReadError::Unexpected(fault)) => Err(BlobError::Io(fault)),
    }
}
