//! `MainRepairIntake`: the main server's `RepairIntake` (AZ-4515, pieces AZ-4516). A data server offers its verified copy
//! of a file the main server needs repaired, in pieces that fit the public proxy's request body limit. The first piece
//! (nothing staged yet) reads the record while the file is still committed and marked unavailable and the data server
//! enrolled (else `NotEligible`: not damaged, already repaired, uploading, being collected, unknown sender). The pieces
//! are staged under the main server's own staging root, `<root>/<data server id>/<blob id>.part` (owner-only, synced
//! before the length counts), so a cut offer resumes from the staged length, also after a restart. When the staged
//! length reaches the stated one, the record is read again and 04's `offer` checks the complete candidate against it and
//! installs it only when it passes and the held file does not, clearing the unavailable mark. An installed repair writes
//! one `blob_repaired` audit row with ids only: the blob and the data server it came from.
//!
//! Offers run one at a time in the main server's process (ADR-002: one API process) from the second eligibility read to
//! the audit row, so two data servers offering the same file at once give one repair and one `NotEligible`. Receiving a
//! piece holds no such lock: a slow sender holds back no other. One piece of one offer is received at a time; a piece
//! that arrives while another of the same offer is being received is answered with the staged length and reads nothing.
//!
//! A lent computer offers its proven copy the same way (AZ-4744, [`MainRepairIntake::for_lent`]), with less trust: its
//! right to offer and the stated length are checked against the record on every piece, so it never stages more than the
//! file's own length, and a rejected copy stops counting as proven, so the computer is not asked for it again before it
//! proved a new one. A slow or bad computer holds back no other sender.
//!
//! The decision runs in a task of its own that the request awaits, so a request dropped mid-decision (the sender gone)
//! never leaves a file installed without its audit row. A decision that failed keeps the complete candidate staged;
//! the next piece of that offer, at any offset (the sender's opening empty piece too), asks for the decision again.

use std::collections::HashSet;
use std::future::poll_fn;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, PoisonError};

use contracts::{
    BlobError, ByteStream, MovedFiles, OfferOutcome, PieceOutcome, RepairIntake, RepairIntakeError,
    RepairOutcome, StoredAnswers, StoredBlobs, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_db::Db;
use sc_observability::{log_error, log_warn};
use tokio::sync::Mutex;
use uuid::Uuid;

use super::source_repo::{self, SenderKind};
use super::staging::Staging;
use crate::{fault, lent};

/// Received bytes are written in pieces of this size, one blocking job each.
const FLUSH_AT: usize = 1 << 20;

pub struct MainRepairIntake {
    decider: Arc<Decider>,
    sender: Sender,
    staging_root: PathBuf,
    receiving: StdMutex<HashSet<(Uuid, Uuid)>>,
}

/// Who offers through an intake.
#[derive(Clone)]
enum Sender {
    DataServer,
    /// The ports tell the stored length a record stands for, and whether the disk has room for it.
    LentComputer(Arc<dyn StoredAnswers>, Arc<dyn MovedFiles>),
}

impl Sender {
    fn kind(&self) -> SenderKind {
        match self {
            Sender::DataServer => SenderKind::DataServer,
            Sender::LentComputer(..) => SenderKind::LentComputer,
        }
    }
}

/// What reads the record and decides a complete candidate; shared with the decision's own task.
struct Decider {
    db: Db,
    stored: Arc<dyn StoredBlobs>,
    audit: AuditWriter,
    one_offer: Mutex<()>,
}

impl MainRepairIntake {
    /// `stored` is the main server's own volume: 04's `FileStoredBlobs` with its unavailable marks, so an installed
    /// or passing file is no longer marked. `staging_root` is a folder of the main server's own, apart from every blob
    /// volume; the pieces of an offer wait there, owner-only.
    pub fn new(
        db: Db,
        stored: Arc<dyn StoredBlobs>,
        audit: AuditWriter,
        staging_root: &Path,
    ) -> Self {
        MainRepairIntake {
            decider: Arc::new(Decider {
                db,
                stored,
                audit,
                one_offer: Mutex::new(()),
            }),
            sender: Sender::DataServer,
            staging_root: staging_root.to_path_buf(),
            receiving: StdMutex::new(HashSet::new()),
        }
    }

    /// The intake for lent computers. It decides together with this one, so the same file offered by a data server
    /// and a lent computer at once is repaired once.
    pub fn for_lent(&self, lengths: Arc<dyn StoredAnswers>, moved: Arc<dyn MovedFiles>) -> Self {
        MainRepairIntake {
            decider: Arc::clone(&self.decider),
            sender: Sender::LentComputer(lengths, moved),
            staging_root: self.staging_root.clone(),
            receiving: StdMutex::new(HashSet::new()),
        }
    }

    /// The offer may start or go on: `NotEligible` when the file needs no repair or the sender may not repair it,
    /// `false` when a lent computer states a length the file does not have.
    async fn admitted(
        &self,
        staging: &Staging,
        sender_id: Uuid,
        blob_id: Uuid,
        (stored_len, staged): (u64, u64),
    ) -> Result<bool, RepairIntakeError> {
        let kind = self.sender.kind();
        let record = self
            .decider
            .eligible(staging, kind, sender_id, blob_id)
            .await?;
        let Sender::LentComputer(lengths, moved) = &self.sender else {
            return Ok(true);
        };
        let expected = lengths
            .stored_len_of(record.size)
            .map_err(|error| unexpected("stored length not known", sender_id, error))?;
        if expected != stored_len {
            drop_staged(staging, sender_id, blob_id).await?;
            return Ok(false);
        }
        let fits = staged > 0
            || moved
                .fits_back(stored_len)
                .await
                .map_err(|error| unexpected("room for a repair not read", sender_id, error))?;
        if !fits {
            // The computer keeps its copy and is asked again at its next contact.
            log_error!(
                "a file cannot come back from a lent computer: the main disk is full",
                err_code = "lent_repair_no_room"
            );
            return Err(RepairIntakeError::NotEligible);
        }
        Ok(true)
    }

    /// The staged length of the offer, 0 when nothing is staged. A staged file longer than the stated length is of
    /// another offer and is dropped.
    async fn staged_len(
        &self,
        staging: &Staging,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
    ) -> Result<u64, RepairIntakeError> {
        let held = staging.clone();
        let len = blocking(data_server_id, "staged offer not read", move || {
            held.len(blob_id)
        })
        .await?;
        if len > stored_len {
            drop_staged(staging, data_server_id, blob_id).await?;
            return Ok(0);
        }
        Ok(len)
    }

    /// Marks the offer as being received; `None` when a piece of it is already being received.
    fn begin(&self, data_server_id: Uuid, blob_id: Uuid) -> Option<Receiving<'_>> {
        let key = (data_server_id, blob_id);
        let mut busy = self
            .receiving
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        busy.insert(key).then_some(Receiving {
            busy: &self.receiving,
            key,
        })
    }

    /// Writes the body after the staged bytes, at most up to `stored_len`; returns the staged length, or `None` when
    /// the body is longer than the offer says (the staged bytes are then dropped). A body cut by the connection keeps
    /// the bytes that arrived.
    async fn receive(
        &self,
        staging: &Staging,
        ids: (Uuid, Uuid),
        stored_len: u64,
        staged: u64,
        mut body: ByteStream,
    ) -> Result<Option<u64>, RepairIntakeError> {
        let (data_server_id, blob_id) = ids;
        let mut flushed = staged;
        let mut pending: Vec<u8> = Vec::new();
        let mut total = staged;
        let mut cut = false;
        if staged == 0 {
            // The file exists from the first piece on, also for an offer that is empty.
            flushed = self
                .flush(
                    staging,
                    ids,
                    flushed,
                    Vec::new(),
                    "staged offer not created",
                )
                .await?;
        }
        while let Some(item) = poll_fn(|cx| body.as_mut().poll_next(cx)).await {
            let Ok(piece) = item else {
                cut = true;
                break;
            };
            total += piece.len() as u64;
            if total > stored_len {
                drop_staged(staging, data_server_id, blob_id).await?;
                return Ok(None);
            }
            pending.extend_from_slice(&piece);
            if pending.len() >= FLUSH_AT {
                let bytes = std::mem::take(&mut pending);
                flushed = self
                    .flush(staging, ids, flushed, bytes, "staged offer not written")
                    .await?;
            }
        }
        flushed = self
            .flush(staging, ids, flushed, pending, "staged offer not written")
            .await?;
        if cut {
            log_warn!(
                "repair piece cut",
                err = &*fault::blob_event("repair piece cut", data_server_id, blob_id)
            );
        }
        Ok(Some(flushed))
    }

    async fn flush(
        &self,
        staging: &Staging,
        ids: (Uuid, Uuid),
        at: u64,
        bytes: Vec<u8>,
        what: &'static str,
    ) -> Result<u64, RepairIntakeError> {
        let (data_server_id, blob_id) = ids;
        if bytes.is_empty() && at > 0 {
            return Ok(at);
        }
        let held = staging.clone();
        blocking(data_server_id, what, move || {
            held.create()?;
            held.append(blob_id, at, &bytes)
        })
        .await
    }

    /// Decides the complete candidate in a task of its own, awaited here: the decision runs to its end, audit row
    /// included, even when this request is dropped.
    async fn decide(
        &self,
        staging: Staging,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
    ) -> Result<PieceOutcome, RepairIntakeError> {
        let decider = Arc::clone(&self.decider);
        let kind = self.sender.kind();
        let task = tokio::spawn(async move {
            decider
                .complete(&staging, kind, data_server_id, blob_id, stored_len)
                .await
        });
        match task.await {
            Ok(outcome) => outcome.map(PieceOutcome::Finished),
            Err(error) => {
                log_error!(
                    "repair decision task failed",
                    err =
                        &*fault::caused("repair decision task failed", Some(data_server_id), error)
                );
                Err(RepairIntakeError::Unexpected(fault::blob_event(
                    "repair decision task failed",
                    data_server_id,
                    blob_id,
                )))
            }
        }
    }
}

impl Decider {
    /// The record of `blob_id` while the offer is eligible; `NotEligible` otherwise, with the staged bytes dropped.
    async fn eligible(
        &self,
        staging: &Staging,
        kind: SenderKind,
        data_server_id: Uuid,
        blob_id: Uuid,
    ) -> Result<contracts::BlobRef, RepairIntakeError> {
        let record = source_repo::repairable(&self.db, kind, data_server_id, blob_id)
            .await
            .map_err(|error| {
                let error = match error {
                    sc_db::RunError::Closure(error) | sc_db::RunError::Db(error) => error,
                };
                unexpected("repair record not read", data_server_id, error)
            })?;
        match record {
            Some(record) => Ok(record),
            None => {
                drop_staged(staging, data_server_id, blob_id).await?;
                Err(RepairIntakeError::NotEligible)
            }
        }
    }

    /// The complete candidate: the record is read again, 04 checks the staged file against it and installs it, and an
    /// installed repair is audited. Decided offers drop the staged file; a failure keeps it, so the sender's next piece
    /// (at any offset) asks for the decision again.
    async fn complete(
        &self,
        staging: &Staging,
        kind: SenderKind,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
    ) -> Result<RepairOutcome, RepairIntakeError> {
        let _one = self.one_offer.lock().await;
        let record = self
            .eligible(staging, kind, data_server_id, blob_id)
            .await?;
        let body = staging
            .body(blob_id)
            .map_err(|error| unexpected("staged offer not opened", data_server_id, error))?;
        let outcome = match self.stored.offer(&record, stored_len, body).await {
            Ok(OfferOutcome::Installed) => RepairOutcome::Repaired,
            Ok(OfferOutcome::KeptHeld) => RepairOutcome::KeptHeld,
            Ok(OfferOutcome::Rejected) | Err(BlobError::SizeMismatch) => RepairOutcome::Rejected,
            // The main server's ring holds every key a record names; a missing one is no verdict on the candidate.
            Ok(OfferOutcome::KeyNotHeld) => {
                return Err(RepairIntakeError::Unexpected(fault::event(
                    "repair key not held by the main server",
                    Some(data_server_id),
                )));
            }
            Err(error) => return Err(unexpected("repair not offered", data_server_id, error)),
        };
        drop_staged(staging, data_server_id, blob_id).await?;
        if outcome == RepairOutcome::Repaired {
            let sender = match kind {
                SenderKind::DataServer => "data_server",
                SenderKind::LentComputer => "storage_machine",
            };
            let event = AuditEvent {
                subject: Some(SubjectRef {
                    subject_type: "blob",
                    id: blob_id,
                }),
                detail: AuditDetail::new().with_id(sender, data_server_id),
                ..AuditEvent::new(AuditEventKind::BlobRepaired)
            };
            // The file is already installed and its mark cleared; a lost audit row is reported as a failure of
            // this offer (the data server counts it as not repaired) and logged by the caller.
            self.audit
                .record(event)
                .await
                .map_err(|error| unexpected("repair not audited", data_server_id, error))?;
        }
        if outcome == RepairOutcome::Rejected && kind == SenderKind::LentComputer {
            self.not_proven(data_server_id, blob_id).await?;
        }
        Ok(outcome)
    }

    /// The copy failed the main server's own check: it no longer counts, and the computer is asked to fetch the file
    /// again once the main server has it.
    async fn not_proven(&self, machine_id: Uuid, blob_id: Uuid) -> Result<(), RepairIntakeError> {
        lent::copies_lost(&self.db, machine_id, &[blob_id])
            .await
            .map_err(|error| unexpected("rejected copy not recorded", machine_id, error))
    }
}

/// The offer is being received while this lives.
struct Receiving<'a> {
    busy: &'a StdMutex<HashSet<(Uuid, Uuid)>>,
    key: (Uuid, Uuid),
}

impl Drop for Receiving<'_> {
    fn drop(&mut self) {
        self.busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
    }
}

#[async_trait]
impl RepairIntake for MainRepairIntake {
    async fn offer_piece(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, RepairIntakeError> {
        let staging = Staging::new(&self.staging_root, data_server_id);
        let staged = self
            .staged_len(&staging, data_server_id, blob_id, stored_len)
            .await?;
        let checked_always = self.sender.kind() == SenderKind::LentComputer;
        if (staged == 0 || checked_always)
            && !self
                .admitted(&staging, data_server_id, blob_id, (stored_len, staged))
                .await?
        {
            self.decider.not_proven(data_server_id, blob_id).await?;
            return Ok(PieceOutcome::Finished(RepairOutcome::Rejected));
        }
        if offset != staged && !whole(staged, stored_len) {
            return Ok(PieceOutcome::Staged { received: staged });
        }
        let Some(_receiving) = self.begin(data_server_id, blob_id) else {
            return Ok(PieceOutcome::Staged { received: staged });
        };
        // Another piece may have ended between the length read and the claim.
        let staged = self
            .staged_len(&staging, data_server_id, blob_id, stored_len)
            .await?;
        // A complete candidate whose decision failed before is decided again, whatever this piece carries.
        if whole(staged, stored_len) {
            return self
                .decide(staging, data_server_id, blob_id, stored_len)
                .await;
        }
        if offset != staged {
            return Ok(PieceOutcome::Staged { received: staged });
        }
        let ids = (data_server_id, blob_id);
        let Some(received) = self
            .receive(&staging, ids, stored_len, staged, body)
            .await?
        else {
            if checked_always {
                self.decider.not_proven(data_server_id, blob_id).await?;
            }
            return Ok(PieceOutcome::Finished(RepairOutcome::Rejected));
        };
        if received < stored_len {
            return Ok(PieceOutcome::Staged { received });
        }
        self.decide(staging, data_server_id, blob_id, stored_len)
            .await
    }
}

/// Every byte of a non-empty offer is staged. An empty offer is never whole before its first piece made the file.
fn whole(staged: u64, stored_len: u64) -> bool {
    stored_len > 0 && staged == stored_len
}

async fn drop_staged(
    staging: &Staging,
    data_server_id: Uuid,
    blob_id: Uuid,
) -> Result<(), RepairIntakeError> {
    let held = staging.clone();
    blocking(data_server_id, "staged offer not removed", move || {
        held.remove(blob_id)
    })
    .await
}

/// Runs a blocking staging call on the blocking pool.
async fn blocking<T, F>(
    data_server_id: Uuid,
    what: &'static str,
    job: F,
) -> Result<T, RepairIntakeError>
where
    T: Send + 'static,
    F: FnOnce() -> io::Result<T> + Send + 'static,
{
    match tokio::task::spawn_blocking(job).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(unexpected(what, data_server_id, error)),
        Err(_) => Err(RepairIntakeError::Unexpected(fault::event(
            what,
            Some(data_server_id),
        ))),
    }
}

fn unexpected<E>(what: &'static str, data_server_id: Uuid, error: E) -> RepairIntakeError
where
    E: std::error::Error + Send + Sync + 'static,
{
    RepairIntakeError::Unexpected(fault::caused(what, Some(data_server_id), error))
}
