//! Ports of 21 data_server (ADR-019): optional data servers that keep verified copies of every stored file.
//! An installation has one main server and zero or more data servers; every per-server operation takes the
//! data server's id. The main server role issues join codes, authenticates data servers, seals key bundles and
//! hands out stored files; the data server role runs the copy, removal, repair and check-in steps.
//!
//! Contracts: `_docs/02_document/contracts/21_data_server/`.

mod keys;
mod main_role;
mod model;
mod replication;
mod server_role;

pub use keys::{Confirmed, KeyDelivery, KeyDeliveryError, KeyGate, SealedBundle};
pub use main_role::{
    CopySource, CopySourceError, DataServerAuthError, DataServerAuthenticator, DataServerEnrolment,
    DataServerStatusBoard, EnrolmentError, MAX_COPY_PIECE, PieceOutcome, RepairIntake,
    RepairIntakeError, RepairOutcome, StatusBoardError,
};
pub use model::{
    AddedDataServer, DataServerIdentity, DataServerPublicKey, DataServerState, DataServerView,
    Enrolled, Holder, RepairNeed, RepairPage, WantedBlob, WantedPage,
};
pub use replication::{ReplicationAccess, ReplicationAccessError, ReplicationLogin, ScramVerifier};
pub use server_role::{
    ActiveAlarm, AlarmCode, CheckInOutcome, CopyStatusItem, CopyStepSummary, DataServerRun,
    DataServerRunError, KeyRefresh, RemovalStepSummary, RepairStepSummary, SelfCheckSummary,
};
