//! The open reading connections of the main server, at most one per computer, and the reads that wait on each. Everything is
//! in memory: a restart closes the connections, and the computers open them again.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use contracts::{ForeignFrame, LentChannel, LentChannels, LentReadError, async_trait};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::{Instant, timeout};
use uuid::Uuid;

use super::frames::{Answer, ReadRequest, decode_answer};

/// The most requests open to one computer, abandoned ones whose answer still arrives included.
const OPEN_REQUESTS: usize = 8;

/// A read that got no further for this long fails.
const SILENCE: Duration = Duration::from_secs(10);

/// A read of `len` bytes ends after [`SILENCE`] and the time they take at this rate, however steadily they drip.
const SLOWEST_BYTES_PER_SECOND: u64 = 64 << 10;

fn longest(len: u32) -> Duration {
    SILENCE + Duration::from_secs(u64::from(len) / SLOWEST_BYTES_PER_SECOND)
}

#[derive(Default)]
pub struct LentReadingHub {
    connections: Arc<Mutex<HashMap<Uuid, Arc<Connection>>>>,
    next: AtomicU64,
}

struct Connection {
    /// Which of a computer's connections this is, so that an ended one never takes a newer one out.
    number: u64,
    slots: Arc<Semaphore>,
    reads: Mutex<Reads>,
}

struct Reads {
    /// Gone once the connection must end: the channel then runs dry, no new read starts.
    outgoing: Option<mpsc::UnboundedSender<Bytes>>,
    next: u32,
    open: HashMap<u32, Open>,
    last_frame: Instant,
}

struct Open {
    /// The reader; a closed one gave up, and what still arrives for it is dropped.
    reader: mpsc::UnboundedSender<Answer>,
    left: usize,
    _slot: OwnedSemaphorePermit,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LentReadingHub {
    pub(super) fn connected(&self) -> Vec<Uuid> {
        lock(&self.connections).keys().copied().collect()
    }

    pub(super) async fn read(
        &self,
        machine_id: Uuid,
        blob_id: Uuid,
        offset: u64,
        len: u32,
    ) -> Result<Bytes, LentReadError> {
        let connection = lock(&self.connections).get(&machine_id).cloned();
        let connection = connection.ok_or(LentReadError::Unreachable)?;
        let slot = timeout(SILENCE, Arc::clone(&connection.slots).acquire_owned())
            .await
            .map_err(|_| LentReadError::Unreachable)?
            .map_err(|_| LentReadError::Unreachable)?;
        let began = Instant::now();
        let until = began + longest(len);
        let mut parts = connection.ask(slot, blob_id, offset, len)?;
        let len = len as usize;
        let mut bytes = BytesMut::with_capacity(len);
        while bytes.len() < len {
            let patience = SILENCE.min(until.saturating_duration_since(Instant::now()));
            match timeout(patience, parts.recv()).await {
                Ok(Some(Answer::Part(part))) => bytes.extend_from_slice(&part),
                Ok(Some(Answer::NotHeld)) => return Err(LentReadError::NotHeld),
                Ok(None) => return Err(LentReadError::Unreachable),
                Err(_) => {
                    connection.close_if_silent_since(began);
                    return Err(LentReadError::Unreachable);
                }
            }
        }
        Ok(bytes.freeze())
    }
}

impl Connection {
    fn ask(
        &self,
        slot: OwnedSemaphorePermit,
        blob_id: Uuid,
        offset: u64,
        len: u32,
    ) -> Result<mpsc::UnboundedReceiver<Answer>, LentReadError> {
        // Unbounded, but never more than the requested length waits in it.
        let (reader, parts) = mpsc::unbounded_channel();
        let mut reads = lock(&self.reads);
        let outgoing = reads.outgoing.clone().ok_or(LentReadError::Unreachable)?;
        let id = reads.next;
        reads.next = reads.next.wrapping_add(1);
        reads.open.insert(
            id,
            Open {
                reader,
                left: len as usize,
                _slot: slot,
            },
        );
        let request = ReadRequest {
            id,
            blob_id,
            offset,
            len,
        };
        outgoing
            .send(request.encode())
            .map_err(|_| LentReadError::Unreachable)?;
        Ok(parts)
    }

    fn received(&self, frame: &Bytes) -> Result<(), ForeignFrame> {
        let (id, answer) = decode_answer(frame).ok_or(ForeignFrame)?;
        let mut reads = lock(&self.reads);
        reads.last_frame = Instant::now();
        let read = reads.open.get_mut(&id).ok_or(ForeignFrame)?;
        let done = match answer {
            Answer::Part(part) => {
                read.left = read.left.checked_sub(part.len()).ok_or(ForeignFrame)?;
                // A reader that gave up is no fault of the computer.
                drop(read.reader.send(Answer::Part(part)));
                read.left == 0
            }
            Answer::NotHeld => {
                drop(read.reader.send(Answer::NotHeld));
                true
            }
        };
        if done {
            reads.open.remove(&id);
        }
        Ok(())
    }

    /// Every read that waits fails now, and no new one starts.
    fn close(&self) {
        let mut reads = lock(&self.reads);
        reads.outgoing = None;
        reads.open.clear();
        self.slots.close();
    }

    /// A computer that sent nothing at all since `began` is gone, although its socket may not know yet.
    fn close_if_silent_since(&self, began: Instant) {
        let silent = lock(&self.reads).last_frame <= began;
        if silent {
            self.close();
        }
    }
}

struct HubChannel {
    machine_id: Uuid,
    connection: Arc<Connection>,
    connections: Arc<Mutex<HashMap<Uuid, Arc<Connection>>>>,
    outgoing: mpsc::UnboundedReceiver<Bytes>,
}

impl LentChannels for LentReadingHub {
    fn open(&self, machine_id: Uuid) -> Box<dyn LentChannel> {
        let (sender, outgoing) = mpsc::unbounded_channel();
        let connection = Arc::new(Connection {
            number: self.next.fetch_add(1, Ordering::Relaxed),
            slots: Arc::new(Semaphore::new(OPEN_REQUESTS)),
            reads: Mutex::new(Reads {
                outgoing: Some(sender),
                next: 0,
                open: HashMap::new(),
                last_frame: Instant::now(),
            }),
        });
        let earlier = lock(&self.connections).insert(machine_id, Arc::clone(&connection));
        if let Some(earlier) = earlier {
            earlier.close();
        }
        Box::new(HubChannel {
            machine_id,
            connection,
            connections: Arc::clone(&self.connections),
            outgoing,
        })
    }
}

#[async_trait]
impl LentChannel for HubChannel {
    async fn next(&mut self) -> Option<Bytes> {
        self.outgoing.recv().await
    }

    fn received(&mut self, frame: Bytes) -> Result<(), ForeignFrame> {
        self.connection.received(&frame)
    }
}

impl Drop for HubChannel {
    fn drop(&mut self) {
        self.connection.close();
        let mut connections = lock(&self.connections);
        if connections
            .get(&self.machine_id)
            .is_some_and(|current| current.number == self.connection.number)
        {
            connections.remove(&self.machine_id);
        }
    }
}
