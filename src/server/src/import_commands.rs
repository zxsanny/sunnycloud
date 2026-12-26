//! `admin import <FOLDER> --account <ID> [--into <PATH>]` (AZ-4718): walks the folder (links are listed, never
//! followed), then 03's `FolderImport` plans the run, creates the folders and writes one file at a time. Progress
//! goes to stderr every `cli_progress_interval`; a SIGINT stops after the file under way.

use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, UNIX_EPOCH};

use bytes::Bytes;
use contracts::{
    ByteStream, FileOutcome, FolderImport, ImportError, MasterKeyring, ReadyFile, SkipReason,
    Skipped, SourceEntry, SourceKind, StreamError,
};
use futures_core::Stream;
use sc_clock::Timestamp;
use sc_error::ErrorCode;
use sc_observability::log_error;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, ReadBuf};
use tokio::time::{Interval, MissedTickBehavior, interval};
use uuid::Uuid;

use crate::commands::ImportArgs;
use crate::error::CliError;
use crate::exit::Exit;
use crate::handler::Call;
use crate::import_source::{open_file, printable};
use crate::key_commands::refusal as key_refusal;
use crate::operator_log;
use crate::outcome::{Class, Outcome};
use crate::settings::CliSettings;

/// How much of a source file one read asks for; 03 makes the 2 MiB blocks.
const READ_CHUNK: usize = 256 * 1024;

/// The name shown for a directory entry the walk could not read at all.
const UNREADABLE_ENTRY: &str = "(unreadable entry)";

#[derive(Default)]
struct Totals {
    imported: u64,
    conflict_copies: u64,
    skipped: Vec<Skipped>,
    /// Files handled so far, in the order of the plan.
    done: usize,
}

pub(crate) async fn run(args: &ImportArgs, call: &Call<'_>) -> Result<Outcome, CliError> {
    let account = Uuid::parse_str(&args.account)
        .map_err(|_| CliError::Usage(format!("`{}` is not an account id", args.account)))?;
    let root = args.folder.clone();
    if !root.is_dir() {
        return Err(CliError::Usage(format!(
            "`{}` is not a folder",
            root.display()
        )));
    }
    // Every write encrypts under the current master key, so the key ring loads first, as `serve` does.
    let keyring = call.services.get::<dyn MasterKeyring>().await?;
    keyring.load_and_verify().await.map_err(key_refusal)?;
    let import = call.services.get::<dyn FolderImport>().await?;
    let progress_every = call.services.get::<CliSettings>().await?.progress_interval;
    let mut ticker = interval(progress_every);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticker.tick().await;

    say(call, "import: reading the source folder\n");
    let found = Arc::new(AtomicU64::new(0));
    let (walk_root, counter) = (root.clone(), Arc::clone(&found));
    let walked = tokio::task::spawn_blocking(move || walk(&walk_root, &counter));
    let Some(walked) = ticking(call, &mut ticker, walked, || {
        format!(
            "import: {} entries found so far\n",
            found.load(Ordering::Relaxed)
        )
    })
    .await
    else {
        return Ok(stopped_early());
    };
    let entries = walked
        .map_err(|error| failure(ImportError::Unexpected(Box::new(error))))?
        .map_err(|error| {
            CliError::Usage(format!("`{}` cannot be read: {error}", root.display()))
        })?;
    say(
        call,
        &format!(
            "import: {} entries found; comparing them with the person's files\n",
            entries.len()
        ),
    );
    let planned = import.plan(account, &args.into, &entries);
    let Some(plan) = ticking(call, &mut ticker, planned, || {
        "import: still comparing with the person's files\n".to_owned()
    })
    .await
    else {
        return Ok(stopped_early());
    };
    let plan = plan.map_err(failure)?;
    say(
        call,
        &format!(
            "import: {} files to write ({} bytes), {} already there, {} skipped, {} folders to create\n",
            plan.files.len(),
            plan.new_bytes,
            plan.already_there,
            plan.skipped.len(),
            plan.folders.len()
        ),
    );
    let prepared = import.prepare(account, &plan);
    let Some(ready) = ticking(call, &mut ticker, prepared, || {
        format!("import: still creating {} folders\n", plan.folders.len())
    })
    .await
    else {
        return Ok(stopped_early());
    };
    let ready = ready.map_err(failure)?;

    let mut totals = Totals {
        skipped: plan.skipped.clone(),
        ..Totals::default()
    };
    let read_bytes = Arc::new(AtomicU64::new(0));
    let mut interrupted = false;
    for file in &ready {
        if call.cancel.is_cancelled() {
            interrupted = true;
            break;
        }
        let counter = Arc::clone(&read_bytes);
        let progress = move |bytes: u64| {
            counter.fetch_add(bytes, Ordering::Relaxed);
        };
        // A SIGINT lets the file under way finish: its upload is not left half-sent.
        let written = write_one(import.as_ref(), account, &root, file, &progress);
        tokio::pin!(written);
        let outcome = loop {
            tokio::select! {
                outcome = &mut written => break outcome,
                _ = ticker.tick() => say(call, &progress_line(totals.done, ready.len(), &read_bytes, plan.new_bytes)),
            }
        };
        match outcome {
            Ok(FileOutcome::Imported) => totals.imported += 1,
            Ok(FileOutcome::ConflictCopy) => totals.conflict_copies += 1,
            Ok(FileOutcome::Skipped(reason)) => totals.skipped.push(Skipped {
                path: file.path.clone(),
                reason,
            }),
            Err(error) => {
                summary(call, &totals, ready.len(), &read_bytes, plan.new_bytes);
                // What failed matters more than a missing log entry, which is in the server log.
                let _ = record(call, account, &totals).await;
                return Err(failure(error));
            }
        }
        totals.done += 1;
    }
    summary(call, &totals, ready.len(), &read_bytes, plan.new_bytes);
    let recorded = record(call, account, &totals).await;
    let class = if interrupted {
        Class::Interrupted
    } else {
        Class::Success
    };
    let skipped: Vec<Value> = totals
        .skipped
        .iter()
        .map(|skip| json!({"path": skip.path.join("/"), "reason": reason_text(&skip.reason)}))
        .collect();
    Ok(Outcome::new(class)
        .field(
            "files_found",
            plan.files.len() as u64 + plan.already_there + plan.skipped.len() as u64,
        )
        .field("imported", totals.imported)
        .field("conflict_copies", totals.conflict_copies)
        .field("already_there", plan.already_there)
        .field("folders_created", plan.folders.len() as u64)
        .field("bytes_read", read_bytes.load(Ordering::Relaxed))
        .field("skipped", skipped)
        .field("interrupted", interrupted)
        .recorded(recorded))
}

/// Runs `work`, printing `line()` at every tick; `None` when a SIGINT comes first (the work is dropped: before the
/// files, nothing half-done is left but folders, which a re-run reuses).
async fn ticking<T>(
    call: &Call<'_>,
    ticker: &mut Interval,
    work: impl Future<Output = T>,
    line: impl Fn() -> String,
) -> Option<T> {
    tokio::pin!(work);
    loop {
        tokio::select! {
            done = &mut work => return Some(done),
            _ = ticker.tick() => say(call, &line()),
            () = call.cancel.cancelled() => return None,
        }
    }
}

/// A run that wrote files is in the activity log, also when it stopped half-way.
async fn record(call: &Call<'_>, account: Uuid, totals: &Totals) -> bool {
    let files = totals.imported + totals.conflict_copies;
    files == 0
        || operator_log::record(call.services, "files_imported", Some(account), Some(files)).await
}

fn stopped_early() -> Outcome {
    Outcome::new(Class::Interrupted)
        .field("imported", 0u64)
        .field("interrupted", true)
}

/// The last progress line and every skip, also when the run stops on a refusal.
fn summary(call: &Call<'_>, totals: &Totals, total: usize, bytes: &AtomicU64, total_bytes: u64) {
    say(call, &progress_line(totals.done, total, bytes, total_bytes));
    say(
        call,
        &format!(
            "import: {} imported, {} kept as conflict copies, {} skipped\n",
            totals.imported,
            totals.conflict_copies,
            totals.skipped.len()
        ),
    );
    for skip in &totals.skipped {
        say(
            call,
            &format!(
                "skipped: {} ({})\n",
                printable(&skip.path.join("/")),
                printable(&reason_text(&skip.reason))
            ),
        );
    }
}

async fn write_one(
    import: &dyn FolderImport,
    account: Uuid,
    root: &Path,
    file: &ReadyFile,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<FileOutcome, ImportError> {
    let (root, path) = (root.to_path_buf(), file.path.clone());
    let opened = tokio::task::spawn_blocking(move || open_file(&root, &path))
        .await
        .map_err(|error| ImportError::Unexpected(Box::new(error)))?;
    match opened {
        Ok(opened) => {
            let body = file_stream(tokio::fs::File::from_std(opened));
            import.import_file(account, file, body, progress).await
        }
        Err(reason) => Ok(FileOutcome::Skipped(reason)),
    }
}

fn file_stream(file: tokio::fs::File) -> ByteStream {
    Box::pin(FileStream {
        file: Some(file),
        buffer: vec![0; READ_CHUNK],
    })
}

/// A source file as chunks of at most [`READ_CHUNK`] bytes; the first read error ends it.
struct FileStream {
    file: Option<tokio::fs::File>,
    buffer: Vec<u8>,
}

impl Stream for FileStream {
    type Item = Result<Bytes, StreamError>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        let Some(file) = this.file.as_mut() else {
            return Poll::Ready(None);
        };
        let mut read = ReadBuf::new(&mut this.buffer);
        match Pin::new(file).poll_read(cx, &mut read) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(())) if read.filled().is_empty() => {
                this.file = None;
                Poll::Ready(None)
            }
            Poll::Ready(Ok(())) => Poll::Ready(Some(Ok(Bytes::copy_from_slice(read.filled())))),
            Poll::Ready(Err(error)) => {
                this.file = None;
                Poll::Ready(Some(Err(StreamError::Source(Box::new(error)))))
            }
        }
    }
}

/// Every entry under `root`, a folder before its content, names sorted; links and unreadable entries are listed
/// as such and not entered. `found` counts the entries for the progress line; a root that cannot be listed is an error.
fn walk(root: &Path, found: &AtomicU64) -> std::io::Result<Vec<SourceEntry>> {
    let listed = std::fs::read_dir(root)?;
    let mut entries = Vec::new();
    walk_listed(listed, root, &[], &mut entries, found);
    Ok(entries)
}

fn walk_folder(folder: &Path, at: &[String], entries: &mut Vec<SourceEntry>, found: &AtomicU64) {
    match std::fs::read_dir(folder) {
        Ok(listed) => walk_listed(listed, folder, at, entries, found),
        Err(error) => entries.push(SourceEntry {
            path: at.to_vec(),
            kind: SourceKind::Unreadable {
                reason: error.to_string(),
            },
        }),
    }
}

fn walk_listed(
    listed: std::fs::ReadDir,
    folder: &Path,
    at: &[String],
    entries: &mut Vec<SourceEntry>,
    found: &AtomicU64,
) {
    let mut children = Vec::new();
    for child in listed {
        match child {
            Ok(child) => children.push(child),
            // The entry has no name to show: the folder is named, with the reason.
            Err(error) => entries.push(SourceEntry {
                path: [at, &[UNREADABLE_ENTRY.to_owned()]].concat(),
                kind: SourceKind::Unreadable {
                    reason: format!("an entry of `{}`: {error}", folder.display()),
                },
            }),
        }
    }
    children.sort_by_key(|child| child.file_name());
    for child in children {
        found.fetch_add(1, Ordering::Relaxed);
        let name = child.file_name();
        let mut path = at.to_vec();
        path.push(name.to_string_lossy().into_owned());
        if name.to_str().is_none() {
            let reason = "the name is not UTF-8".to_owned();
            entries.push(SourceEntry {
                path,
                kind: SourceKind::Unreadable { reason },
            });
            continue;
        }
        let kind = match std::fs::symlink_metadata(child.path()) {
            Err(error) => SourceKind::Unreadable {
                reason: error.to_string(),
            },
            Ok(meta) if meta.file_type().is_symlink() => SourceKind::Link,
            Ok(meta) if meta.is_dir() => SourceKind::Folder,
            Ok(meta) if meta.is_file() => SourceKind::File {
                size: meta.len(),
                mtime: mtime(&meta),
            },
            Ok(_) => SourceKind::Unreadable {
                reason: "not a regular file".to_owned(),
            },
        };
        let is_folder = kind == SourceKind::Folder;
        entries.push(SourceEntry {
            path: path.clone(),
            kind,
        });
        if is_folder {
            walk_folder(&child.path(), &path, entries, found);
        }
    }
}

fn mtime(meta: &std::fs::Metadata) -> Timestamp {
    let since_epoch = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .unwrap_or(Duration::ZERO);
    Timestamp::from_unix_micros(i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX))
}

fn progress_line(done: usize, total: usize, bytes: &AtomicU64, total_bytes: u64) -> String {
    format!(
        "import: {done} of {total} files, {} of {total_bytes} bytes\n",
        bytes.load(Ordering::Relaxed)
    )
}

fn reason_text(reason: &SkipReason) -> String {
    match reason {
        SkipReason::Link => "a link".to_owned(),
        SkipReason::Unreadable(why) => format!("unreadable: {why}"),
        SkipReason::RefusedName(why) => format!("a name sunnycloud refuses: {why}"),
        SkipReason::SameNameAs(other) => format!("the same name as `{other}`"),
        SkipReason::FileInTheWay => "a file of this name is there".to_owned(),
        SkipReason::FolderInTheWay => "a folder of this name is there".to_owned(),
        SkipReason::InVault => "in a vault".to_owned(),
        SkipReason::UnderSkippedFolder => "its folder was skipped".to_owned(),
        SkipReason::ChangedWhileReading => "it changed while it was read; run again".to_owned(),
    }
}

fn say(call: &Call<'_>, line: &str) {
    if let Err(error) = call.terminal.write_stderr(line) {
        log_error!("admin import: cannot write the progress line", err = &error);
    }
}

fn failure(error: ImportError) -> CliError {
    let (code, exit) = match &error {
        ImportError::AccountNotFound => (ErrorCode::NotFound, Exit::Usage),
        ImportError::AccountNotActive => (ErrorCode::AccountNotActive, Exit::Failed),
        ImportError::TargetInvalid(..)
        | ImportError::TargetNotAFolder(_)
        | ImportError::TargetInVault(_) => (ErrorCode::InvalidRequest, Exit::Usage),
        ImportError::NoSpace { .. } | ImportError::QuotaExceeded => {
            (ErrorCode::QuotaExceeded, Exit::Failed)
        }
        ImportError::StorageFull => (ErrorCode::FreeSpaceFloor, Exit::Failed),
        ImportError::Busy => (ErrorCode::Overloaded, Exit::Failed),
        ImportError::TreeChanged(_) => (ErrorCode::EditedSince, Exit::Failed),
        ImportError::Unexpected(_) => (ErrorCode::Internal, Exit::Failed),
    };
    CliError::Operator {
        code: code.as_str(),
        detail: format!("admin import: {error}"),
        exit,
    }
}
