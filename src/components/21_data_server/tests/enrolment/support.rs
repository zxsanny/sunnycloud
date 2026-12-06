//! A main server for the enrolment tests: a real PostgreSQL 18 (`DATABASE_URL`, a superuser URL) through the key
//! delivery tests' environment, a manual clock, a real 04 keyring (key pairs and the public key check), a settable
//! database epoch standing for 05's (a restore is followed by an epoch bump) and a recording replication double
//! (AZ-4518 owns the real one).

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use contracts::{
    DataServerPublicKey, EpochAdmin, EpochAdminError, HeadReport, KeyringTransfer, Marker,
    MarkerStatus, ReplicationAccess, ReplicationAccessError, ReplicationLogin, ScramVerifier,
    async_trait,
};
use sc_clock::{Clock, ManualClock, Timestamp};
use sc_observability::{BuildInfo, Metrics};
use sc_testdb::clock_at_start;
use sunnycloud_data_server::{
    DEFAULT_JOIN_CODE_TTL, EnrolmentMetrics, EnrolmentPorts, MainAuthenticator, MainEnrolment,
};
use uuid::Uuid;

pub use crate::kd::{DataServer, Env};

/// What the replication port was asked, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Create(Uuid),
    Remove(Uuid),
}

/// Records `create` and `remove`; with `fail_create` set, `create` answers `HistoryCapNotSet` and records nothing.
#[derive(Default)]
pub struct RecordingReplication {
    calls: Mutex<Vec<Call>>,
    pub fail_create: AtomicBool,
}

impl RecordingReplication {
    pub fn calls(&self) -> Vec<Call> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn push(&self, call: Call) {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(call);
    }
}

#[async_trait]
impl ReplicationAccess for RecordingReplication {
    async fn create(&self, id: Uuid) -> Result<ReplicationLogin, ReplicationAccessError> {
        if self.fail_create.load(Ordering::SeqCst) {
            return Err(ReplicationAccessError::HistoryCapNotSet);
        }
        self.push(Call::Create(id));
        let name = format!("sc_ds_{}", id.simple());
        Ok(ReplicationLogin {
            login_name: name.clone(),
            slot_name: name,
        })
    }

    async fn set_verifier(&self, _: Uuid, _: &ScramVerifier) -> Result<(), ReplicationAccessError> {
        panic!("enrolment must not set a replication password (key delivery, AZ-4540)");
    }

    async fn remove(&self, id: Uuid) -> Result<(), ReplicationAccessError> {
        self.push(Call::Remove(id));
        Ok(())
    }
}

/// The database epoch as 05 reports it; `restore` stands for a restore followed by `admin epoch-bump`.
pub struct Epoch(AtomicI64);

impl Epoch {
    pub fn restore(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl EpochAdmin for Epoch {
    async fn bump_epoch(&self, _: Timestamp) -> Result<i64, EpochAdminError> {
        panic!("enrolment must not bump the epoch");
    }

    async fn marker_status(&self) -> Result<MarkerStatus, EpochAdminError> {
        let db_epoch = self.0.load(Ordering::SeqCst);
        Ok(MarkerStatus {
            db_epoch,
            marker: Marker::Present(db_epoch),
        })
    }

    async fn head_report(&self) -> Result<HeadReport, EpochAdminError> {
        panic!("enrolment must not read the feed heads");
    }
}

/// The main server's enrolment and authenticator over one environment, and what they were wired to.
pub struct Main {
    pub enrolment: MainEnrolment,
    pub auth: MainAuthenticator,
    pub clock: Arc<ManualClock>,
    pub replication: Arc<RecordingReplication>,
    pub epoch: Arc<Epoch>,
    pub metrics: Arc<EnrolmentMetrics>,
    pub transfer: Arc<dyn KeyringTransfer>,
}

impl Main {
    pub fn new(env: &Env) -> Main {
        let clock = clock_at_start();
        let replication = Arc::new(RecordingReplication::default());
        let epoch = Arc::new(Epoch(AtomicI64::new(1_794_052_800)));
        let metrics = Metrics::new(BuildInfo {
            version: "test",
            commit: "test",
            test_clock: true,
        })
        .expect("metrics");
        let metrics = Arc::new(EnrolmentMetrics::register(&metrics).expect("enrolment metrics"));
        let transfer: Arc<dyn KeyringTransfer> =
            Arc::new(DataServer::new(env, "main").keyring(env));
        let enrolment = MainEnrolment::new(
            env.api.clone(),
            env.audit(),
            clock.clone(),
            EnrolmentPorts {
                transfer: transfer.clone(),
                replication: replication.clone(),
                epoch: epoch.clone(),
                metrics: metrics.clone(),
                join_code_ttl: DEFAULT_JOIN_CODE_TTL,
            },
        );
        let auth = MainAuthenticator::new(env.api.clone(), clock.clone(), epoch.clone());
        Main {
            enrolment,
            auth,
            clock,
            replication,
            epoch,
            metrics,
            transfer,
        }
    }

    /// A real X-Wing public key from 04.
    pub fn public_key(&self) -> DataServerPublicKey {
        let (_, public) = self.transfer.new_recipient().expect("key pair");
        DataServerPublicKey(public)
    }

    pub fn now(&self) -> Timestamp {
        self.clock.now_utc()
    }
}

/// Every column of a `data_servers` row as text, to look for a raw secret in it.
pub const ROW_TEXT: &str =
    "SELECT count(*) FROM data_servers d WHERE d::text LIKE '%' || $1 || '%'";

/// Audit rows of `action` about data server `id`.
pub fn audit_rows(action: &str, id: Uuid) -> String {
    format!(
        "SELECT count(*) FROM audit_log WHERE event = 'admin_action' AND detail->>'action' = '{action}' \
         AND subject_type = 'data_server' AND subject_id = '{id}'"
    )
}
