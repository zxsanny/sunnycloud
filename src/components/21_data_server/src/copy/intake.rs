//! `MainRepairIntake`: the main server's `RepairIntake` (AZ-4515). A data server offers its verified copy of a file
//! the main server needs repaired; one system-scope statement reads the record while the file is still committed and
//! marked unavailable and the data server enrolled (else `NotEligible`: not damaged, already repaired, uploading,
//! being collected, unknown sender), then 04's `offer` checks the candidate against that record and installs it only
//! when it passes and the held file does not, clearing the unavailable mark. An installed repair writes one
//! `blob_repaired` audit row with ids only: the blob and the data server it came from.
//!
//! Offers run one at a time in the main server's process (ADR-002: one API process), from the eligibility read to the
//! audit row, so two data servers offering the same file at once give one repair and one `NotEligible`.

use std::sync::Arc;

use contracts::{
    BlobError, ByteStream, OfferOutcome, RepairIntake, RepairIntakeError, RepairOutcome,
    StoredBlobs, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_db::Db;
use tokio::sync::Mutex;
use uuid::Uuid;

use super::source_repo;
use crate::fault;

pub struct MainRepairIntake {
    db: Db,
    stored: Arc<dyn StoredBlobs>,
    audit: AuditWriter,
    one_offer: Mutex<()>,
}

impl MainRepairIntake {
    /// `stored` is the main server's own volume: 04's `FileStoredBlobs` with its unavailable marks, so an installed
    /// or passing file is no longer marked.
    pub fn new(db: Db, stored: Arc<dyn StoredBlobs>, audit: AuditWriter) -> Self {
        MainRepairIntake {
            db,
            stored,
            audit,
            one_offer: Mutex::new(()),
        }
    }
}

#[async_trait]
impl RepairIntake for MainRepairIntake {
    async fn offer(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
        body: ByteStream,
    ) -> Result<RepairOutcome, RepairIntakeError> {
        let _one = self.one_offer.lock().await;
        let record = source_repo::repairable(&self.db, data_server_id, blob_id)
            .await
            .map_err(|error| {
                let error = match error {
                    sc_db::RunError::Closure(error) | sc_db::RunError::Db(error) => error,
                };
                unexpected("repair record not read", data_server_id, error)
            })?
            .ok_or(RepairIntakeError::NotEligible)?;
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
        if outcome == RepairOutcome::Repaired {
            let event = AuditEvent {
                subject: Some(SubjectRef {
                    subject_type: "blob",
                    id: blob_id,
                }),
                detail: AuditDetail::new().with_id("data_server", data_server_id),
                ..AuditEvent::new(AuditEventKind::BlobRepaired)
            };
            // The file is already installed and its mark cleared; a lost audit row is reported as a failure of
            // this offer (the data server counts it as not repaired) and logged by the caller.
            self.audit
                .record(event)
                .await
                .map_err(|error| unexpected("repair not audited", data_server_id, error))?;
        }
        Ok(outcome)
    }
}

fn unexpected<E>(what: &'static str, data_server_id: Uuid, error: E) -> RepairIntakeError
where
    E: std::error::Error + Send + Sync + 'static,
{
    RepairIntakeError::Unexpected(fault::caused(what, Some(data_server_id), error))
}
