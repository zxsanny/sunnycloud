//! The transfers of one page: each missing file is pulled by id in byte ranges from the holders the wanted list
//! names, in their order, continuing from the bytes already staged; a holder that fails hands over to the next one at
//! the same offset. The complete file is offered to 04, which checks it against its record and installs it. At most
//! `lanes` files move at a time. A holder that fails in an unexpected way (or that the link does not know) and a range
//! piece that fails are logged with ids only.

use std::future::poll_fn;
use std::sync::Arc;

use contracts::{BlobError, ByteRange, Fault, Holder, OfferOutcome, WantedBlob};
use sc_observability::log_warn;
use tokio::task::JoinSet;
use uuid::Uuid;

use super::engine::{Halt, Shared, StepError};
use super::link::LinkError;
use super::record_repo::Record;
use super::staging::Staging;
use crate::fault;

pub(super) struct Planned {
    pub item: WantedBlob,
    pub record: Record,
}

/// Why a file handed to the transfers was not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotCounted {
    /// 04 refused it for space.
    NoSpace,
    /// No listed holder delivered it (cut, not available, failed).
    NotFetched,
}

#[derive(Debug, Default)]
pub(super) struct Fetched {
    pub verified: u64,
    pub rejected: u64,
    pub waiting_for_key: u64,
    pub refused_for_space: u64,
    /// The files not counted, by blob id, in the order they finished.
    pub not_counted: Vec<(Uuid, NotCounted)>,
    /// Files handed to the transfers.
    pub attempted: u64,
    /// Files every listed holder failed in an unexpected way, and the first such failure.
    pub broken: u64,
    pub fault: Option<Fault>,
}

enum FileOutcome {
    /// 04 installed it, or kept a held copy that passes.
    Verified,
    /// The bytes failed 04's check; the staged bytes are dropped, so the next pass fetches the file again.
    Rejected,
    WaitingForKey,
    /// 04 refused it for space; the staged bytes stay.
    NoSpace,
    /// No listed holder delivered it this time; the staged bytes stay for the next pass.
    NotFetched,
    /// Every listed holder failed in an unexpected way (the first failure); the staged bytes stay.
    Broken(Fault),
}

/// Why one holder did not deliver the rest of a file.
enum PullFailure {
    Link(LinkError),
    /// The range ended early, failed midway or ran long; what arrived before is kept.
    Cut,
    Local(Fault),
}

/// Copies `batch`, `lanes` at a time. A main server that every listed holder of a file found unreachable or
/// refusing ends the step once the running transfers finish; no new one starts.
pub(super) async fn run(shared: &Arc<Shared>, batch: Vec<Planned>) -> Result<Fetched, StepError> {
    let mut fetched = Fetched::default();
    let mut queue = batch.into_iter();
    let mut running = JoinSet::new();
    let mut failure: Option<StepError> = None;
    loop {
        while failure.is_none() && running.len() < shared.settings.lanes {
            let Some(planned) = queue.next() else {
                break;
            };
            let shared = Arc::clone(shared);
            fetched.attempted += 1;
            let blob_id = planned.item.blob_id;
            running.spawn(async move { (blob_id, copy_file(&shared, planned).await) });
        }
        let Some(joined) = running.join_next().await else {
            break;
        };
        let outcome = joined.map_err(|error| {
            StepError::Unexpected(fault::caused(
                "copy task failed",
                Some(shared.data_server_id),
                error,
            ))
        });
        let (blob_id, result) = match outcome {
            Ok(joined) => joined,
            Err(error) => {
                failure.get_or_insert(error);
                continue;
            }
        };
        match result {
            Ok(FileOutcome::Verified) => fetched.verified += 1,
            Ok(FileOutcome::Rejected) => fetched.rejected += 1,
            Ok(FileOutcome::WaitingForKey) => fetched.waiting_for_key += 1,
            Ok(FileOutcome::NoSpace) => {
                fetched.refused_for_space += 1;
                fetched.not_counted.push((blob_id, NotCounted::NoSpace));
            }
            Ok(FileOutcome::NotFetched) => {
                fetched.not_counted.push((blob_id, NotCounted::NotFetched));
            }
            Ok(FileOutcome::Broken(fault)) => {
                fetched.broken += 1;
                fetched.fault.get_or_insert(fault);
                fetched.not_counted.push((blob_id, NotCounted::NotFetched));
            }
            Err(error) => {
                failure.get_or_insert(error);
            }
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(fetched),
    }
}

async fn copy_file(shared: &Shared, planned: Planned) -> Result<FileOutcome, StepError> {
    let Planned { item, record } = planned;
    let Record {
        blob: record,
        account_id,
        kind,
        ..
    } = record;
    let (id, blob_id, len) = (shared.data_server_id, item.blob_id, item.stored_len);
    let mut staged = staging(shared, move |staging| staging.len(blob_id)).await?;
    if staged > len {
        staging(shared, move |staging| staging.remove(blob_id)).await?;
        staged = 0;
    }
    if staged < len {
        // Every listed holder unreachable or refusing means the main server cannot be reached for this file; every
        // one failing in an unexpected way makes the file broken.
        let (mut halted, mut refused) = (true, false);
        let (mut broken, mut only_broken) = (None, true);
        let mut complete = false;
        for holder in &item.holders {
            match pull(shared, *holder, blob_id, len, &mut staged).await {
                Ok(()) => {
                    complete = true;
                    break;
                }
                Err(PullFailure::Local(fault)) => return Err(StepError::Unexpected(fault)),
                Err(PullFailure::Link(LinkError::Unreachable)) => only_broken = false,
                Err(PullFailure::Link(LinkError::Refused)) => {
                    (refused, only_broken) = (true, false)
                }
                Err(PullFailure::Link(error @ LinkError::Unexpected(_))) => {
                    let fault = fault::caused("copy holder failed", Some(id), error);
                    log_warn!("copy holder failed", err = &*fault);
                    broken.get_or_insert(fault);
                    halted = false;
                }
                Err(PullFailure::Link(error @ LinkError::UnknownHolder)) => {
                    let fault = fault::caused("copy holder unknown to the link", Some(id), error);
                    log_warn!("copy holder unknown to the link", err = &*fault);
                    (halted, only_broken) = (false, false);
                }
                Err(PullFailure::Link(_) | PullFailure::Cut) => {
                    (halted, only_broken) = (false, false)
                }
            }
        }
        if !complete {
            return match (halted, refused, broken) {
                (true, true, _) => Err(StepError::Halt(Halt::Refused)),
                (true, false, _) => Err(StepError::Halt(Halt::Unreachable)),
                (false, _, Some(fault)) if only_broken => Ok(FileOutcome::Broken(fault)),
                (false, _, _) => Ok(FileOutcome::NotFetched),
            };
        }
    }
    // The owners line goes first, so a copy 04 installs is never left without one (D23); a line for a copy that
    // then fails is harmless.
    let owners = shared.owners.clone();
    tokio::task::spawn_blocking(move || owners.append(account_id, blob_id, kind))
        .await
        .map_err(|error| {
            StepError::Unexpected(fault::caused("owners task failed", Some(id), error))
        })?
        .map_err(|error| {
            StepError::Unexpected(fault::caused("owners line not written", Some(id), error))
        })?;
    let body = staging(shared, move |staging| staging.body(blob_id)).await?;
    match shared.ports.stored.offer(&record, len, body).await {
        Ok(OfferOutcome::Installed | OfferOutcome::KeptHeld) => {
            staging(shared, move |staging| staging.remove(blob_id)).await?;
            Ok(FileOutcome::Verified)
        }
        Ok(OfferOutcome::Rejected) | Err(BlobError::SizeMismatch) => {
            staging(shared, move |staging| staging.remove(blob_id)).await?;
            Ok(FileOutcome::Rejected)
        }
        Ok(OfferOutcome::KeyNotHeld) => Ok(FileOutcome::WaitingForKey),
        Err(BlobError::NoSpace | BlobError::FreeSpaceFloor) => Ok(FileOutcome::NoSpace),
        Err(error) => Err(StepError::Unexpected(fault::caused(
            "copy not offered",
            Some(id),
            error,
        ))),
    }
}

/// Fetches the rest of the file from `holder`, one range at a time, each written and synced before the next.
async fn pull(
    shared: &Shared,
    holder: Holder,
    blob_id: Uuid,
    len: u64,
    staged: &mut u64,
) -> Result<(), PullFailure> {
    while *staged < len {
        let start = *staged;
        let end = start.saturating_add(shared.settings.range_size).min(len) - 1;
        let want = usize::try_from(end - start + 1).map_err(|_| PullFailure::Cut)?;
        let mut body = shared
            .ports
            .link
            .open_range(holder, blob_id, ByteRange { start, end })
            .await
            .map_err(PullFailure::Link)?;
        let mut bytes = Vec::with_capacity(want);
        let mut cut = false;
        while let Some(piece) = poll_fn(|cx| body.as_mut().poll_next(cx)).await {
            match piece {
                Ok(piece) if bytes.len() + piece.len() <= want => bytes.extend_from_slice(&piece),
                Ok(piece) => {
                    bytes.extend_from_slice(&piece[..want - bytes.len()]);
                    cut = true;
                    break;
                }
                // A failed piece is a cut transfer: the bytes before it are kept and the next holder or pass resumes.
                Err(error) => {
                    let fault = fault::caused("copy range cut", Some(shared.data_server_id), error);
                    log_warn!("copy range cut", err = &*fault);
                    cut = true;
                    break;
                }
            }
        }
        drop(body);
        let received = bytes.len();
        if received > 0 {
            *staged = staging_io(shared, move |staging| {
                staging.append(blob_id, start, &bytes)
            })
            .await
            .map_err(PullFailure::Local)?;
        }
        if cut || received < want {
            return Err(PullFailure::Cut);
        }
    }
    Ok(())
}

/// Runs `job` on the staging folder on the blocking pool.
async fn staging<T, F>(shared: &Shared, job: F) -> Result<T, StepError>
where
    T: Send + 'static,
    F: FnOnce(&Staging) -> std::io::Result<T> + Send + 'static,
{
    staging_io(shared, job).await.map_err(StepError::Unexpected)
}

async fn staging_io<T, F>(shared: &Shared, job: F) -> Result<T, Fault>
where
    T: Send + 'static,
    F: FnOnce(&Staging) -> std::io::Result<T> + Send + 'static,
{
    let (folder, id) = (shared.staging.clone(), shared.data_server_id);
    tokio::task::spawn_blocking(move || job(&folder))
        .await
        .map_err(|error| fault::caused("staging task failed", Some(id), error))?
        .map_err(|error| fault::caused("staging file failed", Some(id), error))
}
