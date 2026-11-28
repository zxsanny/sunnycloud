//! The host side of IT-13-7: a checkpoint store and a result sink that survive a kill and write a timeline, the
//! gate that holds `save_batch` until the run is dropped, and what a restarted host does.

use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use sync_core::{
    BatchRecord, BatchReport, BatchRunError, BatchSink, CheckpointStore, FileSource,
    HttpSyncClient, MemoryCheckpointStore, SkippedFile, SmallFile, StoreError, UploadCheckpoint,
};
use sync_core_proto::BatchEntry;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::stack_support::{Entry, Match, Proxy};

pub(crate) const STAGED: Match = Match::Prefix("/api/v1/staged-uploads/");
pub(crate) const BATCH: Match = Match::Exact("/api/v1/commits:batch");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Save(Uuid),
    Clear(Uuid),
    Report(Uuid),
}

#[derive(Default)]
pub(crate) struct Timeline(Mutex<Vec<(Instant, Event)>>);

impl Timeline {
    pub(crate) fn push(&self, event: Event) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((Instant::now(), event));
    }

    pub(crate) fn events(&self) -> Vec<(Instant, Event)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Holds the thread that reached it until the test dropped the run, so the kill lands exactly there.
pub(crate) struct Gate {
    pub(crate) reached: Notify,
    pub(crate) release: Mutex<Receiver<()>>,
}

impl Gate {
    pub(crate) fn new() -> (Arc<Self>, Sender<()>) {
        let (release_tx, release_rx) = channel();
        let gate = Arc::new(Self {
            reached: Notify::new(),
            release: Mutex::new(release_rx),
        });
        (gate, release_tx)
    }

    pub(crate) fn pass(&self) {
        self.reached.notify_one();
        let release = self.release.lock().unwrap_or_else(PoisonError::into_inner);
        if release.recv().is_err() {
            eprintln!("gate released by a dropped sender");
        }
    }
}

/// A `MemoryCheckpointStore` that writes its batch calls to the timeline and can hold the next `save_batch`.
pub(crate) struct SpyStore {
    pub(crate) inner: MemoryCheckpointStore,
    pub(crate) timeline: Arc<Timeline>,
    pub(crate) gate: Mutex<Option<Arc<Gate>>>,
}

impl CheckpointStore for SpyStore {
    fn load(&self, local_key: &str) -> Result<Option<UploadCheckpoint>, StoreError> {
        self.inner.load(local_key)
    }

    fn save(&self, local_key: &str, checkpoint: UploadCheckpoint) -> Result<(), StoreError> {
        self.inner.save(local_key, checkpoint)
    }

    fn clear(&self, local_key: &str) -> Result<(), StoreError> {
        self.inner.clear(local_key)
    }

    fn save_batch(&self, record: BatchRecord) -> Result<(), StoreError> {
        let commit_id = record.commit_id;
        self.inner.save_batch(record)?;
        self.timeline.push(Event::Save(commit_id));
        let gate = self
            .gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(gate) = gate {
            gate.pass();
        }
        Ok(())
    }

    fn load_batches(&self) -> Result<Vec<BatchRecord>, StoreError> {
        self.inner.load_batches()
    }

    fn clear_batch(&self, commit_id: Uuid) -> Result<(), StoreError> {
        self.inner.clear_batch(commit_id)?;
        self.timeline.push(Event::Clear(commit_id));
        Ok(())
    }
}

/// The host's results: kept across kills.
pub(crate) struct Sink {
    pub(crate) timeline: Arc<Timeline>,
    pub(crate) reports: Mutex<Vec<BatchReport>>,
}

impl BatchSink for Sink {
    fn on_batch(&self, report: BatchReport) -> Result<(), StoreError> {
        self.timeline.push(Event::Report(report.commit_id));
        self.reports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(report);
        Ok(())
    }
}

impl Sink {
    pub(crate) fn reported(&self) -> BTreeSet<Uuid> {
        self.reports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .flat_map(|report| report.entries.iter().map(|entry| entry.staged_key))
            .collect()
    }
}

/// What a restarted host does: replay the stored batches, then send the files no batch holds yet.
pub(crate) async fn restart(
    client: &HttpSyncClient,
    store: &Arc<SpyStore>,
    sink: &Arc<Sink>,
    files: &[SmallFile],
) -> Result<Vec<SkippedFile>, BatchRunError> {
    let recorded: BTreeSet<Uuid> = store
        .load_batches()
        .expect("memory store reads")
        .iter()
        .flat_map(|record| record.entries.iter().map(|entry| entry.staged_key))
        .collect();
    let table: Vec<(Uuid, Arc<dyn FileSource>)> = files
        .iter()
        .map(|file| (file.entry.staged_key, Arc::clone(&file.source)))
        .collect();
    let resolve = move |entry: &BatchEntry| {
        table
            .iter()
            .find(|(key, _)| *key == entry.staged_key)
            .map(|(_, source)| Arc::clone(source))
    };
    let mut skipped = client
        .resume_batches(store.clone(), sink.clone(), &resolve)
        .await?;
    let done = sink.reported();
    let remaining: Vec<SmallFile> = files
        .iter()
        .filter(|file| {
            !recorded.contains(&file.entry.staged_key) && !done.contains(&file.entry.staged_key)
        })
        .cloned()
        .collect();
    if !remaining.is_empty() {
        skipped.extend(
            client
                .upload_small(remaining, store.clone(), sink.clone())
                .await?,
        );
    }
    Ok(skipped)
}

pub(crate) fn staged_ok(proxy: &Proxy) -> usize {
    proxy
        .entries()
        .iter()
        .filter(|entry| {
            entry.is("PUT", STAGED) && entry.status.is_some_and(|s| (200..300).contains(&s))
        })
        .count()
}

pub(crate) fn batch_ids(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.is("POST", BATCH))
        .map(|entry| {
            entry.request_json()["commit_id"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}
