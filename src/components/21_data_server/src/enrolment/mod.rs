//! `DataServerEnrolment` on the main server (D9): the admin adds a data server and gets a one-time join code; the data
//! server exchanges it with its public key for its own token; the admin lists, rotates and revokes. Join codes and
//! tokens are stored only as SHA-256 hashes; every change is audited with ids only; refused joins are counted.
//!
//! Order of a join, so a failure leaves no half-enrolled row and no transaction is held across a port: the public
//! key is checked (04's `check_recipient`, no I/O), the code is looked up (one short read), the database epoch is
//! read (05's `EpochAdmin`), the replication login and slot are created (`ReplicationAccess::create`, idempotent,
//! without a usable password, D21), and only then one statement enrols the row if the code is still unused and
//! unexpired, with its audit row. A failure before that statement leaves the code usable for a retry; a login made
//! for a code that then expired or lost a race has no enrolled row, which AZ-4518's sweep removes.

mod auth;
mod repo;

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    Actor, AddedDataServer, DataServerEnrolment, DataServerPublicKey, DataServerState,
    DataServerView, Enrolled, EnrolmentError, EpochAdmin, KeyringTransfer, ReplicationAccess,
    async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_ids::{new_id, sha256_token};
use sc_observability::{Counter, Metrics, NoLabels, ObsError, log_warn};
use uuid::Uuid;

use crate::{admin, credential, fault};

pub use auth::MainAuthenticator;

/// The join code's lifetime when the configuration names none (AC-1: short).
pub const DEFAULT_JOIN_CODE_TTL: Duration = Duration::from_secs(15 * 60);

/// The longest name a data server may have (the table's check).
const MAX_NAME_CHARS: usize = 100;

const SUBJECT: &str = "data_server";

/// `data_server_join_refusals_total`: every refused join (unknown, used, expired or revoked code, or a public key
/// the sealing suite refuses), AC-2. Starts at 0 so the series is in the first scrape.
pub struct EnrolmentMetrics {
    join_refusals: Counter<NoLabels>,
}

impl EnrolmentMetrics {
    pub fn register(metrics: &Metrics) -> Result<Self, ObsError> {
        let join_refusals = metrics.counter::<NoLabels>("data_server_join_refusals_total")?;
        join_refusals.inc_by(NoLabels, 0);
        Ok(EnrolmentMetrics { join_refusals })
    }

    /// The refusals counted since start.
    pub fn join_refusals(&self) -> u64 {
        self.join_refusals.get(NoLabels)
    }
}

pub struct MainEnrolment {
    db: Db,
    audit: AuditWriter,
    clock: Arc<dyn Clock>,
    transfer: Arc<dyn KeyringTransfer>,
    replication: Arc<dyn ReplicationAccess>,
    epoch: Arc<dyn EpochAdmin>,
    metrics: Arc<EnrolmentMetrics>,
    join_code_ttl: Duration,
}

/// The ports and settings of [`MainEnrolment`].
pub struct EnrolmentPorts {
    /// 04's sealing suite; only `check_recipient` is used here.
    pub transfer: Arc<dyn KeyringTransfer>,
    /// Creates and removes the data servers' replication logins and slots (AZ-4518).
    pub replication: Arc<dyn ReplicationAccess>,
    /// The database epoch an enrolment is bound to (05, AC-6).
    pub epoch: Arc<dyn EpochAdmin>,
    pub metrics: Arc<EnrolmentMetrics>,
    /// How long a join code works; [`DEFAULT_JOIN_CODE_TTL`] when the configuration names none.
    pub join_code_ttl: Duration,
}

impl MainEnrolment {
    pub fn new(db: Db, audit: AuditWriter, clock: Arc<dyn Clock>, ports: EnrolmentPorts) -> Self {
        MainEnrolment {
            db,
            audit,
            clock,
            transfer: ports.transfer,
            replication: ports.replication,
            epoch: ports.epoch,
            metrics: ports.metrics,
            join_code_ttl: ports.join_code_ttl,
        }
    }

    /// The one answer of every refused join, counted.
    fn refused(&self) -> EnrolmentError {
        self.count_refusal();
        EnrolmentError::JoinRefused
    }

    fn count_refusal(&self) {
        self.metrics.join_refusals.inc(NoLabels);
        log_warn!("data server join refused");
    }
}

#[async_trait]
impl DataServerEnrolment for MainEnrolment {
    async fn add(&self, actor: &Actor, name: &str) -> Result<AddedDataServer, EnrolmentError> {
        check_admin(actor)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(EnrolmentError::InvalidName);
        }
        let id = new_id(self.clock.as_ref());
        let join_code = credential::new_join_code()
            .map_err(|error| unexpected(fault::caused("join code not made", Some(id), error)))?;
        let added_at = self.clock.now_utc();
        let expires_at = added_at
            .checked_add(self.join_code_ttl)
            .ok_or_else(|| unexpected(fault::event("join code expiry out of range", Some(id))))?;
        let code_hash = sha256_token(join_code.expose());
        let row = repo::NewDataServer {
            id,
            name,
            added_at,
            join_code_hash: code_hash.as_bytes(),
            expires_at,
        };
        repo::add(
            &self.db,
            &self.audit,
            &row,
            event(actor, id, "data_server_added"),
        )
        .await
        .map_err(|error| unexpected(fault::caused("data server not added", Some(id), error)))?;
        Ok(AddedDataServer {
            id,
            join_code,
            join_code_expires_at: expires_at,
        })
    }

    fn note_refused_join(&self) {
        self.count_refusal();
    }

    async fn join(
        &self,
        join_code: &str,
        public_key: DataServerPublicKey,
    ) -> Result<Enrolled, EnrolmentError> {
        // A key the KEM refuses is refused like a bad code (the contract's one answer to a join).
        if !self.transfer.check_recipient(&public_key.0) {
            return Err(self.refused());
        }
        let Some(code_hash) = credential::hash_of(join_code, credential::JOIN_CODE_PREFIX) else {
            return Err(self.refused());
        };
        let now = self.clock.now_utc();
        let id = repo::find_code(&self.db, code_hash.as_bytes(), now)
            .await
            .map_err(|error| unexpected(fault::caused("join code not read", None, error)))?;
        let Some(id) = id else {
            return Err(self.refused());
        };
        let epoch = self
            .epoch
            .marker_status()
            .await
            .map_err(|error| unexpected(fault::caused("database epoch not read", Some(id), error)))?
            .db_epoch;
        let login = self.replication.create(id).await.map_err(|error| {
            unexpected(fault::caused(
                "replication login not created",
                Some(id),
                error,
            ))
        })?;
        let token = credential::new_token()
            .map_err(|error| unexpected(fault::caused("token not made", Some(id), error)))?;
        let token_hash = sha256_token(token.expose());
        let enrolment = repo::Enrolment {
            id,
            code_hash: code_hash.as_bytes(),
            token_hash: token_hash.as_bytes(),
            public_key: &public_key.0,
            at: now,
            epoch,
            login: &login.login_name,
            slot: &login.slot_name,
        };
        let event = AuditEvent {
            subject: Some(subject(id)),
            detail: AuditDetail::new().with_code("action", "data_server_joined"),
            ..AuditEvent::new(AuditEventKind::AdminAction)
        };
        let enrolled = repo::enrol(&self.db, &self.audit, &enrolment, event)
            .await
            .map_err(|error| unexpected(fault::caused("enrolment not stored", Some(id), error)))?;
        if !enrolled {
            return Err(self.refused());
        }
        Ok(Enrolled { id, token })
    }

    async fn list(&self, actor: &Actor) -> Result<Vec<DataServerView>, EnrolmentError> {
        check_admin(actor)?;
        let db_epoch = self
            .epoch
            .marker_status()
            .await
            .map_err(|error| unexpected(fault::caused("database epoch not read", None, error)))?
            .db_epoch;
        let rows = repo::list(&self.db)
            .await
            .map_err(|error| unexpected(fault::caused("data servers not listed", None, error)))?;
        rows.into_iter().map(|row| view(row, db_epoch)).collect()
    }

    async fn rotate(&self, actor: &Actor, data_server_id: Uuid) -> Result<(), EnrolmentError> {
        check_admin(actor)?;
        let event = event(
            actor,
            data_server_id,
            "data_server_token_rotation_requested",
        );
        let rotated = repo::rotate(
            &self.db,
            &self.audit,
            data_server_id,
            self.clock.now_utc(),
            event,
        )
        .await
        .map_err(|error| {
            unexpected(fault::caused(
                "rotation not recorded",
                Some(data_server_id),
                error,
            ))
        })?;
        if rotated {
            Ok(())
        } else {
            Err(EnrolmentError::NotFound)
        }
    }

    /// The row is revoked first (its token is refused from that commit on, its pending replication verifier
    /// cleared), then its replication login and slot are removed and its connections ended through the port. A
    /// failed removal is `Unexpected` after the revoke; AZ-4518's sweep removes logins without an enrolled row.
    async fn revoke(&self, actor: &Actor, data_server_id: Uuid) -> Result<(), EnrolmentError> {
        check_admin(actor)?;
        let id = Some(data_server_id);
        let event = event(actor, data_server_id, "data_server_revoked");
        let revoked = repo::revoke(
            &self.db,
            &self.audit,
            data_server_id,
            self.clock.now_utc(),
            event,
        )
        .await
        .map_err(|error| unexpected(fault::caused("data server not revoked", id, error)))?;
        if !revoked {
            return Err(EnrolmentError::NotFound);
        }
        self.replication
            .remove(data_server_id)
            .await
            .map_err(|error| unexpected(fault::caused("replication login not removed", id, error)))
    }
}

fn check_admin(actor: &Actor) -> Result<(), EnrolmentError> {
    if admin::may_administer(actor) {
        Ok(())
    } else {
        Err(EnrolmentError::Forbidden)
    }
}

fn subject(id: Uuid) -> SubjectRef {
    SubjectRef {
        subject_type: SUBJECT,
        id,
    }
}

/// An admin's (or the operator's) change of one data server: ids and the action code only.
fn event(actor: &Actor, id: Uuid, action: &'static str) -> AuditEvent {
    let (account, session) = admin::audit_actor(actor);
    AuditEvent {
        actor_account_id: account,
        actor_session_id: session,
        subject: Some(subject(id)),
        detail: AuditDetail::new().with_code("action", action),
        ..AuditEvent::new(AuditEventKind::AdminAction)
    }
}

/// `db_epoch`: an enrolled server whose enrolment is older (or unknown) is refused at authentication, so it is shown
/// as needing a new enrolment, by the same rule as `auth::decide`.
fn view(row: repo::ListedRow, db_epoch: i64) -> Result<DataServerView, EnrolmentError> {
    let (
        id,
        name,
        state,
        added,
        enrolled,
        revoked,
        contact,
        bundle_version,
        key_ids,
        epoch_at_enrol,
    ) = row;
    let state = match state.as_str() {
        "waiting_for_join" => DataServerState::WaitingForJoin,
        "enrolled" => DataServerState::Enrolled,
        "revoked" => DataServerState::Revoked,
        _ => {
            return Err(unexpected(fault::event(
                "unknown data server state",
                Some(id),
            )));
        }
    };
    Ok(DataServerView {
        id,
        name,
        state,
        added_at: Timestamp::from_unix_micros(added),
        enrolled_at: enrolled.map(Timestamp::from_unix_micros),
        revoked_at: revoked.map(Timestamp::from_unix_micros),
        last_contact_at: contact.map(Timestamp::from_unix_micros),
        bundle_version,
        confirmed_key_ids: key_ids,
        needs_new_enrolment: state == DataServerState::Enrolled
            && epoch_at_enrol.is_none_or(|enrolled| enrolled < db_epoch),
    })
}

fn unexpected(fault: contracts::Fault) -> EnrolmentError {
    EnrolmentError::Unexpected(fault)
}
