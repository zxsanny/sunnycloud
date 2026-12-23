//! Content of files: a verified download to a temp file next to the target, then the name.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;

use bytes::Bytes;
use sync_core::{DownloadSink, SyncError, Verified};
use sync_core_proto::{FileHash, RevisionRef};
use tokio::task::JoinSet;
use uuid::Uuid;

use super::names::note_escaped;
use super::pass::{Pass, join};
use super::place::Placed;
use crate::local_index::{Entry, KeptRow};
use crate::pair_worker::{PairServer, Seen, Stop, split};
use crate::platform_fs::{FsError, PlatformFs, TempFile};

/// Downloads at the same time. Each holds one block in memory.
const AT_ONCE: usize = 4;

/// MEASURING ONLY.
fn at_once() -> usize {
    std::env::var("BENCH_AT_ONCE")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(AT_ONCE)
}

fn seals_in_fetch() -> bool {
    std::env::var_os("BENCH_SEAL_IN_FETCH").is_some()
}

#[derive(Debug)]
pub(super) struct Download {
    pub node: Uuid,
    pub path: String,
    /// The name on the server, when `path` has an escaped one.
    pub escaped_from: Option<String>,
    pub revision: Uuid,
    pub hash: FileHash,
    /// The node has a file here already.
    pub replaces: bool,
}

/// Writes what sync-core verified; a block that does not match never gets here.
struct TempSink<T>(Arc<T>, Arc<std::sync::atomic::AtomicBool>);

static ONE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

impl<T: TempFile> DownloadSink for TempSink<T> {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> io::Result<()> {
        if offset > 0 {
            self.1.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.0.write_all_at(offset, &bytes)
    }

    /// The answer of the download says the same; the applier decides by that.
    fn finish(&self, _verified: bool) -> io::Result<()> {
        Ok(())
    }
}

struct Fetched<T> {
    download: Download,
    temp: T,
    answer: Result<Verified, SyncError>,
    sealed: Option<io::Result<crate::platform_fs::FileStat>>,
}

impl<F, S> Pass<F, S>
where
    F: PlatformFs + 'static,
    F::Temp: 'static,
    S: PairServer,
{
    /// Downloads what the placed rows need. When the server cannot be reached any more, nothing new is started and
    /// the error is returned after the rest came to its end.
    pub(super) async fn download_all(&mut self) -> Result<(), Stop> {
        let mut next: VecDeque<KeptRow> =
            std::mem::take(&mut self.downloads).into_values().collect();
        sync_core::bench::mark(&format!("downloads.start {}", next.len()));
        sync_core::bench::dump("before");
        let mut running = JoinSet::new();
        let mut stop = None;
        loop {
            while stop.is_none()
                && running.len() < at_once()
                && let Some(row) = next.pop_front()
            {
                let node = row.item.node_id;
                // Its folder may have moved since.
                let t = std::time::Instant::now();
                let placed = self.place(&row).await?;
                sync_core::bench::add("main.place", t);
                match placed {
                    Placed::Done => self.finish(node)?,
                    Placed::Later(_) | Placed::Waits => {
                        self.waiting.insert(node);
                    }
                    Placed::Download(download) => {
                        let t = std::time::Instant::now();
                        let temp = self.setup.fs.create_new_in(&self.root, &download.path);
                        sync_core::bench::add("main.create_temp", t);
                        match temp {
                            Ok(temp) => {
                                let server = Arc::clone(&self.setup.server);
                                running.spawn(fetch(server, download, temp));
                            }
                            Err(error) => {
                                self.refused("a download", &error);
                                self.waiting.insert(node);
                            }
                        }
                    }
                }
            }
            let t = std::time::Instant::now();
            let Some(done) = running.join_next().await else {
                break;
            };
            sync_core::bench::add("main.wait", t);
            let Some(fetched) = done?? else { continue };
            let node = fetched.download.node;
            if self.settle(fetched, &mut stop)? {
                let t = std::time::Instant::now();
                self.finish(node)?;
                sync_core::bench::add("main.finish_index", t);
            } else {
                self.waiting.insert(node);
            }
        }
        sync_core::bench::dump("downloads");
        sync_core::bench::mark("downloads.end");
        self.waiting.extend(next.iter().map(|row| row.item.node_id));
        stop.map_or(Ok(()), |error: SyncError| Err(error.into()))
    }

    /// Whether the file is in place now.
    fn settle(
        &mut self,
        fetched: Fetched<F::Temp>,
        stop: &mut Option<SyncError>,
    ) -> Result<bool, Stop> {
        let Fetched {
            download,
            temp,
            answer,
            sealed,
        } = fetched;
        let verified = match answer {
            Ok(verified) if verified.file_hash == download.hash => verified,
            Ok(_) => {
                tracing::error!(node = %download.node, "the content is not that of the feed row");
                self.discard(temp);
                return Ok(false);
            }
            Err(error) => {
                self.discard(temp);
                if is_about_this_file(&error) {
                    tracing::warn!(node = %download.node, %error, "a file cannot be downloaded now");
                } else {
                    *stop = Some(error);
                }
                return Ok(false);
            }
        };
        self.put_in_place(&download, temp, verified.mtime_ns, sealed)
    }

    /// The entry is written first, so the file is known when its hint arrives. Until the name is there the index
    /// keeps what the entry was, and a stop in between is undone by [`super::start::recover`].
    fn put_in_place(
        &mut self,
        download: &Download,
        temp: F::Temp,
        mtime_ns: Option<i64>,
        sealed: Option<io::Result<crate::platform_fs::FileStat>>,
    ) -> Result<bool, Stop> {
        let path = &download.path;
        let t = std::time::Instant::now();
        let sealed = sealed.unwrap_or_else(|| temp.seal(mtime_ns));
        sync_core::bench::add("main.sync_all", t);
        let t = std::time::Instant::now();
        let sealed = match sealed {
            Ok(stat) => stat,
            Err(error) => {
                self.refused("a download", &FsError::Io(error));
                self.discard(temp);
                return Ok(false);
            }
        };
        let setup = Arc::clone(&self.setup);
        let sent = setup.link.lock();
        let known = self.entry(path)?;
        let allowed = !sent.contains(&download.node)
            && match &known {
                Some(entry) => {
                    download.replaces
                        && entry.node_id == Some(download.node)
                        && self.is_clean(entry)
                }
                None => !download.replaces && matches!(self.look(path), Seen::Gone),
            };
        if !allowed {
            self.poll_again |= sent.contains(&download.node);
            self.discard(temp);
            return Ok(false);
        }
        let content = Some((download.revision, download.hash));
        let entry = Entry {
            escaped_from: download.escaped_from.clone(),
            ..self.new_entry(path, download.node, content, &sealed)
        };
        sync_core::bench::add("main.checks", t);
        let t = std::time::Instant::now();
        setup.index.begin_write(&entry, download.node)?;
        sync_core::bench::add("main.begin_write_index", t);
        let t = std::time::Instant::now();
        let temp_path = join(split(path).0, temp.name());
        let named = if download.replaces {
            setup.fs.rename_over_in(&self.root, temp, path)
        } else {
            // A file the user makes at this very moment is not replaced.
            drop(temp);
            setup.fs.rename_new(&self.root, &temp_path, path)
        };
        sync_core::bench::add("main.rename", t);
        if let Err(error) = named {
            setup.index.undo_write(self.pair.id, download.node)?;
            self.refused("a download", &error);
            if let Err(error) = setup.fs.remove_stale_temp(&self.root, &temp_path) {
                self.refused("the removal of a temp file", &error);
            }
            return Ok(false);
        }
        if !download.replaces {
            note_escaped(&entry);
        }
        Ok(true)
    }

    fn discard(&self, temp: F::Temp) {
        if let Err(error) = self.setup.fs.discard_temp(&self.root, temp) {
            tracing::warn!(pair_id = self.pair.id, %error, "a temp file stays until the next start");
        }
    }
}

/// `None` when sync-core still holds the sink, which it never does after its answer.
async fn fetch<S: PairServer, T: TempFile + 'static>(
    server: Arc<S>,
    download: Download,
    temp: T,
) -> Result<Option<Fetched<T>>, tokio::task::JoinError> {
    let temp = Arc::new(temp);
    let revision = RevisionRef {
        revision_id: download.revision,
        node_id: download.node,
        content_hash: download.hash,
        client_meta: None,
    };
    let large = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sink = Arc::new(TempSink(Arc::clone(&temp), Arc::clone(&large)));
    let answer = server.download(revision, sink).await;
    let Some(temp) = Arc::into_inner(temp) else {
        return Ok(None);
    };
    let (temp, sealed) = match &answer {
        Ok(verified) if seals_in_fetch() => {
            let mtime_ns = verified.mtime_ns;
            let one = std::env::var_os("BENCH_SEAL_ONE").is_some()
                && large.load(std::sync::atomic::Ordering::Relaxed);
            let _one = if one { ONE.acquire().await.ok() } else { None };
            let t = std::time::Instant::now();
            let (temp, sealed) = tokio::task::spawn_blocking(move || {
                let sealed = temp.seal(mtime_ns);
                (temp, sealed)
            })
            .await?;
            sync_core::bench::add("task.sync_all", t);
            (temp, Some(sealed))
        }
        _ => (temp, None),
    };
    Ok(Some(Fetched {
        download,
        temp,
        answer,
        sealed,
    }))
}

/// The others may go on. A revision that is gone has a newer row, or gets one.
fn is_about_this_file(error: &SyncError) -> bool {
    matches!(
        error,
        SyncError::NotFound
            | SyncError::BlobUnavailable
            | SyncError::HashMismatch { .. }
            | SyncError::Io { .. }
            | SyncError::ProtocolViolation { .. }
    )
}
