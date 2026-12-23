//! One file of a folder import: read the source in blocks, send the blocks the session still needs, commit. A file
//! of zero bytes is staged and committed as a one-entry batch, as every client does.

use std::future::poll_fn;
use std::pin::Pin;

use bytes::{Bytes, BytesMut};
use contracts::{
    BatchCommit, BatchEntry, BatchEntryResult, ByteStream, CommitActor, CommitServiceError,
    CommitUpload, Committed, EntryError, FileOutcome, ImportError, ReadyFile, SkipReason,
    StartUpload, StartUploadOutcome, UploadError,
};
use sc_clock::Clock;
use sc_ids::{BLOCK_SIZE, Hash32, hash_block, new_id};
use sc_observability::log_warn;
use uuid::Uuid;

use crate::stage::one_chunk;
use crate::upload::PgUploadService;

/// The device the imported revisions are made by, in the person's history.
const DEVICE_LABEL: &str = "import";

pub(super) async fn import_file(
    uploads: &PgUploadService,
    clock: &dyn Clock,
    account: Uuid,
    file: &ReadyFile,
    body: ByteStream,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<FileOutcome, ImportError> {
    let mut blocks = Blocks::new(body);
    let Some(name) = file.path.last() else {
        return Err(ImportError::TreeChanged(String::new()));
    };
    let shown = file.path.join("/");
    if file.size == 0 {
        return import_empty(uploads, clock, account, file, name, &shown, blocks).await;
    }
    let key = client_key(file);
    let started = match start(uploads, account, file, name, key.clone()).await {
        Ok(StartUploadOutcome::Started(started)) => started,
        // The plan writes only files that are not there, so this is the receipt of an earlier commit under the same
        // key (a re-run after the person deleted the file): it is written again under a key of its own.
        Ok(StartUploadOutcome::NothingToSend { .. }) => {
            let fresh = format!("{key}:{}", new_id(clock));
            match start(uploads, account, file, name, fresh).await {
                Ok(StartUploadOutcome::Started(started)) => started,
                Ok(StartUploadOutcome::NothingToSend { .. }) => {
                    return Err(ImportError::Unexpected(
                        format!("a new upload key for {} met a commit receipt", place(file)).into(),
                    ));
                }
                Err(error) => return upload_failure(error, &shown),
            }
        }
        Err(error) => return upload_failure(error, &shown),
    };
    let mut blocklist: Vec<Hash32> = Vec::new();
    let mut read: u64 = 0;
    loop {
        let block = match blocks.next().await {
            Ok(Some(block)) => block,
            Ok(None) => break,
            Err(()) => return changed(uploads, account, started.upload_id).await,
        };
        let index = u32::try_from(blocklist.len()).map_err(|_| too_large(file))?;
        let hash = hash_block(&block);
        let length = block.len() as u64;
        read = read.saturating_add(length);
        if read > file.size {
            return changed(uploads, account, started.upload_id).await;
        }
        if started.need_blocks.contains(&index) {
            let sent = uploads
                .put_block(
                    account,
                    started.upload_id,
                    index,
                    hash,
                    one_chunk(block.to_vec()),
                    length,
                )
                .await;
            match sent {
                Ok(_) => {}
                // A resumed session holds blocks of another content of the same size and time.
                Err(UploadError::HashMismatch | UploadError::BlockConflict) => {
                    return changed(uploads, account, started.upload_id).await;
                }
                Err(error) => return upload_failure(error, &shown),
            }
        }
        blocklist.push(hash);
        progress(length);
    }
    if read != file.size {
        return changed(uploads, account, started.upload_id).await;
    }
    let commit = CommitUpload {
        upload_id: started.upload_id,
        parent_id: file.parent_id,
        name: name.clone(),
        base_revision: file.existing.map(|existing| existing.revision_id),
        blocklist,
        client_mtime: Some(file.mtime),
        client_meta: None,
        import_hint: true,
    };
    match uploads.commit_upload(actor(account), commit).await {
        Ok(committed) => Ok(outcome(committed)),
        Err(CommitServiceError::BlocklistMismatch | CommitServiceError::NeedBlocks(_)) => {
            changed(uploads, account, started.upload_id).await
        }
        Err(error) => commit_failure(error, &shown),
    }
}

async fn start(
    uploads: &PgUploadService,
    account: Uuid,
    file: &ReadyFile,
    name: &str,
    client_key: String,
) -> Result<StartUploadOutcome, UploadError> {
    let request = StartUpload {
        parent_id: file.parent_id,
        name: name.to_owned(),
        declared_size: i64::try_from(file.size).map_err(|_| UploadError::SizeTooLarge)?,
        client_key,
        content_hash: None,
        base_revision: file.existing.map(|existing| existing.revision_id),
        client_meta: None,
    };
    uploads.start_upload(account, request).await
}

async fn import_empty(
    uploads: &PgUploadService,
    clock: &dyn Clock,
    account: Uuid,
    file: &ReadyFile,
    name: &str,
    shown: &str,
    mut blocks: Blocks,
) -> Result<FileOutcome, ImportError> {
    if !matches!(blocks.next().await, Ok(None)) {
        return Ok(FileOutcome::Skipped(SkipReason::ChangedWhileReading));
    }
    let staged_key = new_id(clock);
    if let Err(error) = uploads
        .stage_small(account, staged_key, None, one_chunk(Vec::new()), 0)
        .await
    {
        return upload_failure(error, shown);
    }
    let batch = BatchCommit {
        commit_id: new_id(clock),
        entries: vec![BatchEntry {
            staged_key,
            parent_id: file.parent_id,
            name: name.to_owned(),
            base_revision: file.existing.map(|existing| existing.revision_id),
            client_mtime: Some(file.mtime),
            client_meta: None,
            import_hint: true,
        }],
    };
    let result = match uploads.commit_batch(actor(account), batch).await {
        Ok(result) => result,
        Err(error) => return commit_failure(error, shown),
    };
    match result.per_entry.into_iter().next() {
        Some(BatchEntryResult::Committed(committed)) => Ok(outcome(committed)),
        Some(BatchEntryResult::Failed(EntryError::InvalidName)) => Ok(FileOutcome::Skipped(
            SkipReason::RefusedName("refused by the tree".to_owned()),
        )),
        Some(BatchEntryResult::Failed(
            EntryError::ParentGone | EntryError::ParentNotFound | EntryError::NotAFolder,
        )) => Err(ImportError::TreeChanged(shown.to_owned())),
        Some(BatchEntryResult::Failed(other)) => Err(ImportError::Unexpected(
            format!("the commit of {} failed: {other:?}", place(file)).into(),
        )),
        None => Err(ImportError::Unexpected(
            format!("the commit of {} returned no entry", place(file)).into(),
        )),
    }
}

/// Cuts a source stream into blocks of exactly [`BLOCK_SIZE`] bytes (shorter only at the end).
struct Blocks {
    /// `None` once the source has ended: a stream may panic when it is read past its end.
    body: Option<ByteStream>,
    /// What the last chunk held beyond the block it completed.
    pending: Option<Bytes>,
}

impl Blocks {
    fn new(body: ByteStream) -> Self {
        Blocks {
            body: Some(body),
            pending: None,
        }
    }

    /// The next block; `Ok(None)` at the end, `Err` when the source failed.
    async fn next(&mut self) -> Result<Option<Bytes>, ()> {
        let mut block = BytesMut::new();
        while block.len() < BLOCK_SIZE {
            let chunk = match self.pending.take() {
                Some(chunk) => chunk,
                None => {
                    let Some(body) = &mut self.body else {
                        break;
                    };
                    match poll_fn(|cx| Pin::as_mut(body).poll_next(cx)).await {
                        Some(Ok(chunk)) => chunk,
                        Some(Err(error)) => {
                            log_warn!("folder import: the source stream failed", err = &error);
                            return Err(());
                        }
                        None => {
                            self.body = None;
                            break;
                        }
                    }
                }
            };
            let room = BLOCK_SIZE - block.len();
            if chunk.len() > room {
                block.extend_from_slice(&chunk[..room]);
                self.pending = Some(chunk.slice(room..));
            } else {
                block.extend_from_slice(&chunk);
            }
        }
        Ok((!block.is_empty()).then(|| block.freeze()))
    }
}

/// The same file (path, size, modification time) for the same place (folder, revision it replaces) resumes the
/// same session; anything else starts a new one.
fn client_key(file: &ReadyFile) -> String {
    let mut text = file.path.join("\u{0}");
    let base = file
        .existing
        .map(|existing| existing.revision_id.to_string());
    text.push_str(&format!(
        "\u{0}{}\u{0}{}\u{0}{}\u{0}{}",
        file.size,
        file.mtime.as_unix_micros(),
        file.parent_id,
        base.unwrap_or_default()
    ));
    format!("import:{}", hash_block(text.as_bytes()))
}

fn actor(account: Uuid) -> CommitActor {
    CommitActor {
        account_id: account,
        device_label: DEVICE_LABEL.to_owned(),
    }
}

fn outcome(committed: Committed) -> FileOutcome {
    match committed.conflict_copy {
        Some(_) => FileOutcome::ConflictCopy,
        None => FileOutcome::Imported,
    }
}

/// The source failed or its size changed: the session is dropped and the file is tried again by a later run.
async fn changed(
    uploads: &PgUploadService,
    account: Uuid,
    upload_id: Uuid,
) -> Result<FileOutcome, ImportError> {
    if let Err(error) = uploads.abort_upload(account, upload_id).await {
        log_warn!(
            "folder import: aborting the upload of a changed file failed",
            err = &error
        );
    }
    Ok(FileOutcome::Skipped(SkipReason::ChangedWhileReading))
}

fn too_large(file: &ReadyFile) -> ImportError {
    ImportError::Unexpected(format!("{} is too large for one upload", place(file)).into())
}

/// The file in a fault's text, which is logged: its folder and size, never its name or path.
fn place(file: &ReadyFile) -> String {
    format!(
        "a file of {} bytes for the folder {}",
        file.size, file.parent_id
    )
}

fn upload_failure(error: UploadError, shown: &str) -> Result<FileOutcome, ImportError> {
    match error {
        UploadError::InvalidName => Ok(FileOutcome::Skipped(SkipReason::RefusedName(
            "refused by the tree".to_owned(),
        ))),
        UploadError::QuotaExceeded => Err(ImportError::QuotaExceeded),
        UploadError::StorageFull | UploadError::FreeSpaceFloor => Err(ImportError::StorageFull),
        UploadError::AccountNotActive => Err(ImportError::AccountNotActive),
        UploadError::ParentNotFound | UploadError::NotAFolder => {
            Err(ImportError::TreeChanged(shown.to_owned()))
        }
        UploadError::SessionCapReached | UploadError::Overloaded => Err(ImportError::Busy),
        other => Err(ImportError::Unexpected(Box::new(other))),
    }
}

fn commit_failure(error: CommitServiceError, shown: &str) -> Result<FileOutcome, ImportError> {
    match error {
        CommitServiceError::InvalidName => Ok(FileOutcome::Skipped(SkipReason::RefusedName(
            "refused by the tree".to_owned(),
        ))),
        CommitServiceError::AccountNotActive => Err(ImportError::AccountNotActive),
        CommitServiceError::ParentGone
        | CommitServiceError::ParentNotFound
        | CommitServiceError::NotAFolder => Err(ImportError::TreeChanged(shown.to_owned())),
        other => Err(ImportError::Unexpected(Box::new(other))),
    }
}
