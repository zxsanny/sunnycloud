//! Content of files: a verified download to a temp file next to the target, then the name.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;

use bytes::Bytes;
use sync_core::{DownloadSink, SyncError};
use sync_core_proto::{FileHash, RevisionRef};
use tokio::task::{JoinError, JoinSet, spawn_blocking};
use uuid::Uuid;

use super::names::note_escaped;
use super::pass::{Pass, join};
use super::place::Placed;
use crate::local_index::{Entry, KeptRow};
use crate::pair_worker::{PairServer, Seen, Stop, split};
use crate::platform_fs::{FileStat, FsError, PlatformFs, TempFile};

/// Downloads at the same time. A small file is mostly waiting for answers, so many wait together. Each holds one block
/// in memory.
const AT_ONCE: usize = 32;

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
struct TempSink<T>(Arc<T>);

impl<T: TempFile> DownloadSink for TempSink<T> {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> io::Result<()> {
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
    answer: Result<Content, SyncError>,
}

/// What a download brought, and whether it is safe on the disk.
struct Content {
    hash: FileHash,
    sealed: io::Result<FileStat>,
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
        let mut running = JoinSet::new();
        let mut stop = None;
        loop {
            while stop.is_none()
                && running.len() < AT_ONCE
                && let Some(row) = next.pop_front()
            {
                let node = row.item.node_id;
                // Its folder may have moved since.
                match self.place(&row).await? {
                    Placed::Done => self.finish(node)?,
                    Placed::Later(_) | Placed::Waits => {
                        self.waiting.insert(node);
                    }
                    Placed::Download(download) => {
                        match self.setup.fs.create_new_in(&self.root, &download.path) {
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
            let Some(done) = running.join_next().await else {
                break;
            };
            let Some(fetched) = done?? else { continue };
            let node = fetched.download.node;
            if self.settle(fetched, &mut stop)? {
                self.finish(node)?;
            } else {
                self.waiting.insert(node);
            }
        }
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
        } = fetched;
        let sealed = match answer {
            Ok(content) if content.hash == download.hash => content.sealed,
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
        self.put_in_place(&download, temp, sealed)
    }

    /// The entry is written first, so the file is known when its hint arrives. Until the name is there the index
    /// keeps what the entry was, and a stop in between is undone by [`super::start::recover`].
    fn put_in_place(
        &mut self,
        download: &Download,
        temp: F::Temp,
        sealed: io::Result<FileStat>,
    ) -> Result<bool, Stop> {
        let path = &download.path;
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
        setup.index.begin_write(&entry, download.node)?;
        let temp_path = join(split(path).0, temp.name());
        let named = if download.replaces {
            setup.fs.rename_over_in(&self.root, temp, path)
        } else {
            // A file the user makes at this very moment is not replaced.
            drop(temp);
            setup.fs.rename_new(&self.root, &temp_path, path)
        };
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

/// The sync to the disk is part of it, so files do not wait for each other's. `None` when sync-core still holds the
/// sink, which it never does after its answer.
async fn fetch<S: PairServer, T: TempFile + 'static>(
    server: Arc<S>,
    download: Download,
    temp: T,
) -> Result<Option<Fetched<T>>, JoinError> {
    let temp = Arc::new(temp);
    let revision = RevisionRef {
        revision_id: download.revision,
        node_id: download.node,
        content_hash: download.hash,
        client_meta: None,
    };
    let sink = Arc::new(TempSink(Arc::clone(&temp)));
    sync_core::bench::mark("file.start");
    let answer = server.download(revision, sink).await;
    sync_core::bench::mark("file.downloaded");
    sync_core::bench::dump("downloads");
    let Some(temp) = Arc::into_inner(temp) else {
        return Ok(None);
    };
    let (temp, answer) = match answer {
        Ok(verified) => {
            let seal = move || {
                let sealed = temp.seal(verified.mtime_ns);
                let hash = verified.file_hash;
                (temp, Ok(Content { hash, sealed }))
            };
            let sealed = spawn_blocking(seal).await?;
            sync_core::bench::mark("file.sealed");
            sealed
        }
        Err(error) => (temp, Err(error)),
    };
    Ok(Some(Fetched {
        download,
        temp,
        answer,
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
