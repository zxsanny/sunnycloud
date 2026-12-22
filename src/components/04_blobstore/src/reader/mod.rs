//! The `BlobReader` port: the one decrypt path of the crate.
//!
//! The reader keeps no open files and no keys. Each `open` reads the header, unwraps the data key once, and reads
//! and authenticates the first chunk of the range before it returns; later chunks are read by a task that starts
//! when that chunk is taken, one chunk ahead of the consumer, and widens its window up to `blob_read_ahead_chunks`
//! only while the consumer keeps pace (owner decision 2026-11-14), so an idle stream holds one chunk. No plaintext
//! leaves this module before the tag of its chunk has verified.

pub(crate) mod file;
mod finding;
pub(crate) mod finding_repo;
pub(crate) mod lent;
mod probe;
mod stream;

use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::sync::Arc;

use bytes::Bytes;
use contracts::{BlobError, BlobReader, ByteRange, LentReader, PlaintextStream, async_trait};
use sc_audit::AuditWriter;
use sc_clock::Clock;
use sc_db::Db;
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::activity::{ActivityGauge, ActivityGuard};
use crate::config::BlobstoreConfig;
use crate::error::{BlobIds, blob_error_from_db, blob_error_from_io};
use crate::keyring::MasterKeyring;
use crate::layout::{BlobLayout, CHUNK_SIZE, RangeSpan};
use crate::metrics::{BlobMetrics, ReadKind};
use crate::moved::moved_repo;
use file::{OpenedBlob, blob_ids};
use finding::Findings;
use lent::{LentFile, LentPieces};
#[cfg(feature = "sync-hook")]
pub use probe::ReadProbe;
#[cfg(not(feature = "sync-hook"))]
pub(crate) use probe::ReadProbe;
pub(crate) use stream::stream_error;
use stream::{ChunkStream, Pending, ReadAhead, join_failure};

const MAX_HEAD: u32 = CHUNK_SIZE as u32;

pub struct FileBlobReader {
    root: PathBuf,
    window: usize,
    keyring: Arc<MasterKeyring>,
    findings: Arc<Findings>,
    db: Db,
    /// Files that left this disk are read from lent computers; absent in a process that has no connection to them.
    lent: Option<Arc<dyn LentReader>>,
    probe: Arc<ReadProbe>,
    /// Counts the open downloads for the scrub's pause; absent in a process that has no scrub gauge.
    activity: Option<ActivityGauge>,
    /// Observes each `open`; absent in a process that has no registry.
    metrics: Option<Arc<BlobMetrics>>,
    lent_turns: Arc<Semaphore>,
}

/// Reads that may wait for lent computers at the same time, each on a thread of its own.
const LENT_READERS: usize = 64;

impl FileBlobReader {
    /// `config.blob_root` is required. The widest read-ahead window is `blob_read_ahead_chunks`, at least one chunk.
    pub fn new(
        config: &BlobstoreConfig,
        keyring: Arc<MasterKeyring>,
        db: Db,
        audit: AuditWriter,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, BlobError> {
        let root = config
            .blob_root
            .as_deref()
            .filter(|root| !root.is_empty())
            .ok_or_else(|| {
                blob_error_from_io(io::Error::from(ErrorKind::InvalidInput), BlobIds::default())
            })?;
        let window = usize::try_from(config.blob_read_ahead_chunks).unwrap_or(usize::MAX);
        Ok(FileBlobReader {
            root: PathBuf::from(root),
            window: window.clamp(1, Semaphore::MAX_PERMITS),
            keyring,
            findings: Arc::new(Findings::new(db.clone(), audit, clock)),
            db,
            lent: None,
            lent_turns: Arc::new(Semaphore::new(LENT_READERS)),
            probe: Arc::default(),
            activity: None,
            metrics: None,
        })
    }

    /// A file that moved out is read through `lent` (AZ-4749).
    pub fn with_lent(mut self, lent: Arc<dyn LentReader>) -> Self {
        self.lent = Some(lent);
        self
    }

    /// Every stream `open` returns counts in `gauge` from the call until the stream is dropped.
    pub fn with_activity(mut self, gauge: ActivityGauge) -> Self {
        self.activity = Some(gauge);
        self
    }

    /// Every successful `open` adds one observation to `blob_read_duration_seconds`: the time until the first
    /// chunk of the range is authenticated.
    pub fn with_metrics(mut self, metrics: Arc<BlobMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    fn active(&self) -> Option<ActivityGuard> {
        self.activity.as_ref().map(ActivityGauge::enter)
    }

    /// The counters of this reader; the test hook of IT-04-3 and of the read-ahead bound.
    #[cfg(feature = "sync-hook")]
    pub fn probe(&self) -> Arc<ReadProbe> {
        Arc::clone(&self.probe)
    }

    /// Opens the file, unwraps the key and verifies the first chunk of the range in one blocking job. A corrupt
    /// or missing blob is recorded before the error returns. A file that is not here because it moved out is opened on the
    /// computers that hold it, up to `last_chunk`.
    async fn begin(
        &self,
        request: &Request<'_>,
        first_chunk: u64,
        last_chunk: u64,
    ) -> Result<(Arc<OpenedBlob>, Vec<u8>), BlobError> {
        let root = self.root.clone();
        let keyring = Arc::clone(&self.keyring);
        let probe = Arc::clone(&self.probe);
        let wrapped_key = request.wrapped_key.to_vec();
        let (blob_id, master_key_id, layout) =
            (request.blob_id, request.master_key_id, request.layout);
        let open = Arc::new(move || {
            let key_material = (wrapped_key.as_slice(), master_key_id);
            let probe = Arc::clone(&probe);
            let blob = OpenedBlob::open(&root, &keyring, probe, key_material, blob_id, layout)?;
            let first = blob.read_chunk(first_chunk)?;
            Ok((Arc::new(blob), first))
        });
        let here = async || {
            let open = Arc::clone(&open);
            tokio::task::spawn_blocking(move || open())
                .await
                .map_err(|_| join_failure(blob_id))
                .and_then(|outcome| outcome)
        };
        let mut job = here().await;
        if matches!(job, Err(BlobError::BlobMissing))
            && let Some(lent) = &self.lent
        {
            if self.moved_out(blob_id).await? {
                return self
                    .begin_lent(Arc::clone(lent), request, first_chunk, last_chunk)
                    .await;
            }
            // It may have come back between the two looks: only a second miss is a missing file.
            job = here().await;
        }
        if let Err(error) = &job {
            self.findings.note(blob_id, error).await;
        }
        job
    }

    async fn moved_out(&self, blob_id: Uuid) -> Result<bool, BlobError> {
        moved_repo::is_marked(&self.db, blob_id)
            .await
            .map_err(|error| blob_error_from_db(error, blob_ids(blob_id)))
    }

    async fn begin_lent(
        &self,
        lent: Arc<dyn LentReader>,
        request: &Request<'_>,
        first_chunk: u64,
        last_chunk: u64,
    ) -> Result<(Arc<OpenedBlob>, Vec<u8>), BlobError> {
        let (blob_id, layout) = (request.blob_id, request.layout);
        let file = LentFile {
            lent,
            blob_id,
            layout,
            last_chunk,
        };
        let key_material = (request.wrapped_key, request.master_key_id);
        let (cipher, pieces) = LentPieces::open(
            (file, Arc::clone(&self.lent_turns)),
            &self.keyring,
            key_material,
            first_chunk,
        )
        .await?;
        let probe = Arc::clone(&self.probe);
        tokio::task::spawn_blocking(move || {
            let blob = OpenedBlob::from_lent(cipher, pieces, probe, blob_id, layout);
            let first = blob.read_chunk(first_chunk)?;
            Ok((Arc::new(blob), first))
        })
        .await
        .map_err(|_| join_failure(blob_id))?
    }
}

struct Request<'a> {
    blob_id: Uuid,
    wrapped_key: &'a [u8],
    master_key_id: i16,
    layout: BlobLayout,
}

/// A declared size the format can hold; a negative size or one past the chunk counter is `OutOfRange`.
fn layout_of(size: i64) -> Result<BlobLayout, BlobError> {
    let size = u64::try_from(size).map_err(|_| BlobError::OutOfRange)?;
    BlobLayout::new(size).map_err(|_| BlobError::OutOfRange)
}

/// The whole blob when there is no range. An empty blob has one chunk and no bytes.
fn span_of(layout: &BlobLayout, range: Option<ByteRange>) -> Result<RangeSpan, BlobError> {
    match range {
        Some(range) => layout.map_range(range),
        None => Ok(RangeSpan {
            first_chunk: 0,
            last_chunk: layout.chunk_count() - 1,
            skip: 0,
            len: layout.size(),
        }),
    }
}

#[async_trait]
impl BlobReader for FileBlobReader {
    async fn open(
        &self,
        blob_id: Uuid,
        wrapped_key: &[u8],
        master_key_id: i16,
        plaintext_size: i64,
        range: Option<ByteRange>,
    ) -> Result<PlaintextStream, BlobError> {
        let active = self.active();
        let layout = layout_of(plaintext_size)?;
        let span = span_of(&layout, range)?;
        let request = Request {
            blob_id,
            wrapped_key,
            master_key_id,
            layout,
        };
        let began = self.metrics.as_ref().map(|metrics| metrics.begin());
        let (blob, first) = self
            .begin(&request, span.first_chunk, span.last_chunk)
            .await?;
        if let (Some(metrics), Some(began)) = (&self.metrics, began) {
            let kind = if range.is_some() {
                ReadKind::Range
            } else {
                ReadKind::Stream
            };
            metrics.opened(kind, began);
        }
        let mut head = Bytes::from(first);
        head = head.slice(span.skip..);
        head.truncate(usize::try_from(span.len).unwrap_or(usize::MAX));
        let remaining = span.len - head.len() as u64;
        let ahead = (span.last_chunk > span.first_chunk).then(|| Pending {
            task: ReadAhead {
                blob,
                findings: Arc::clone(&self.findings),
                probe: Arc::clone(&self.probe),
                blob_id,
                first: span.first_chunk + 1,
                last: span.last_chunk,
                remaining,
            },
            runtime: Handle::current(),
            max_window: self.window,
        });
        Ok(Box::pin(ChunkStream::new(
            head,
            ahead,
            remaining,
            blob_id,
            Arc::clone(&self.probe),
            active,
        )))
    }

    async fn read_head(
        &self,
        blob_id: Uuid,
        wrapped_key: &[u8],
        master_key_id: i16,
        plaintext_size: i64,
        max_bytes: u32,
    ) -> Result<Bytes, BlobError> {
        if max_bytes > MAX_HEAD {
            return Err(BlobError::OutOfRange);
        }
        let layout = layout_of(plaintext_size)?;
        let request = Request {
            blob_id,
            wrapped_key,
            master_key_id,
            layout,
        };
        let (_, first) = self.begin(&request, 0, 0).await?;
        let mut head = Bytes::from(first);
        head.truncate(max_bytes as usize);
        Ok(head)
    }
}
