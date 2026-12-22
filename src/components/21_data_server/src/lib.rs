//! 21 data_server (ADR-019): optional data servers that keep verified copies of every stored file. The ports
//! it implements are declared in `contracts::data_server`; the rules arrive with tasks AZ-4511 to AZ-4521.
//! It imports `contracts` and helpers only, and no component imports it (ADR-015).
//!
//! Key delivery (AZ-4540, D11, D19 to D21): [`MainKeyDelivery`] is the main server's `KeyDelivery` (the bundle 04
//! seals with 21's extra bytes, its confirmation that makes the bundle's replication password live, and the rotation
//! gate), [`check_current_key`] is the gate at the main server's start, and [`KeyBundleReceiver`] installs a bundle
//! on a data server and switches its replication password on "live". [`scram_verifier`] makes the SCRAM-SHA-256
//! verifier the main server stores while a password waits. Statements: `delivery/key_repo.rs`.
//!
//! Enrolment (AZ-4511, D9): [`MainEnrolment`] is the main server's `DataServerEnrolment` (add with a one-time join
//! code, join, list, rotate, revoke), [`MainAuthenticator`] its `DataServerAuthenticator`, and
//! [`DataServerCredentials`] keeps a data server's key pair seed, id and token. Statements: `enrolment/repo.rs`.
//!
//! Copy (AZ-4513, D22): [`MainCopySource`] is the main server's `CopySource` (the wanted list and stored bytes), and
//! [`CopyEngine`] the data server's copy step over a [`CopyLink`], its space rules read through [`StoredSpace`]. Statements: `copy/source_repo.rs`,
//! `copy/record_repo.rs`.
//!
//! Repair (AZ-4515): [`MainRepairIntake`] is the main server's `RepairIntake` (a data server's verified copy replaces a
//! damaged or missing file, audited `blob_repaired`); `MainCopySource::needs_repair` lists what the main server needs;
//! [`CopyEngine`] runs the data server's `repair_step` and `self_check_step`.
//!
//! Removals (AZ-4514, D12, D13, D23): [`RemovalKeeper`] removes a held copy a delay after its file is gone, stops on a
//! mass deletion until released or kept, and erases a deleted account's copies at once; its holds are read through
//! [`ReplicaLag`] and [`MainClockSkew`]. [`clear_old_enrolments`] clears the folders of earlier enrolments. Statements:
//! `removal/replica_repo.rs`.
//!
//! Replication (AZ-4518, D16, D24): [`MainReplication`] is the main server's `ReplicationAccess`, calling the SECURITY
//! DEFINER functions of `sunnycloud_replication_admin` (`deploy/postgres/initdb.d/20-replication-admin.sql`).
//!
//! Lent computers (AZ-4739, D67 to D70): [`MainLending`] is `StorageLending` (a person adds a computer, it joins, the
//! person or an administrator removes it) and the account hook that sets who may lend; [`MainMachineAuthenticator`]
//! checks its token. Statements: `lending/repo.rs`.
//!
//! Copies on lent computers (AZ-4740, AZ-4741, D66, D68, D69): [`MainLentCopies`] is `LentCopies` (what to fetch, prove
//! and erase) and `LentEraseStop`; [`LentCopyJanitor`] assigns copies, retires those of gone files and checks the
//! answers. Statements: `lent/repo.rs`, `lent/step_repo.rs`.
//!
//! The program on such a computer (AZ-4743): [`Lender`] over a [`LenderLink`] and its [`LentStore`]. It has no key and
//! no database.
//!
//! Reading moved files (AZ-4748): the program's [`ReadingChannel`] keeps one outgoing WebSocket open; on the main server
//! [`LentReadingHub`] holds the open ones and [`MainLentReader`] is `LentReader`. Statements: `reading/repo.rs`.
//!
//! Contracts: `_docs/02_document/contracts/21_data_server/`.

mod admin;
mod config;
mod copy;
mod credential;
mod credentials;
mod dated;
mod db_certificates;
mod delivery;
mod enrolment;
mod extra;
mod fault;
mod https;
mod lender;
mod lending;
mod lent;
mod main_link;
mod main_socket;
mod owner_files;
mod reading;
mod receiver;
mod removal;
mod replication;
mod role;
mod scram;
mod standby;
mod start_check;
mod status;
mod tunnel_client;

pub use config::{DATABASE, DataServerConfig};
pub use copy::{
    CopyEngine, CopyLink, CopyPorts, CopySettings, CopyTally, LinkError, MAX_RANGE_SIZE,
    MAX_WANTED_PAGE, MainCopySource, MainRepairIntake, SpaceGauge, StoredSpace,
};
pub use credential::{JOIN_CODE_PREFIX, TOKEN_PREFIX, presented};
pub use credentials::DataServerCredentials;
pub use dated::{
    DatedCopyError, DatedCopyKeeper, DatedCopyPorts, DatedCopySettings, DatedCopySettingsError,
    DatedCopyStep, PgDatedCopies,
};
pub use db_certificates::DatabaseCertificates;
pub use delivery::MainKeyDelivery;
pub use enrolment::{
    DEFAULT_JOIN_CODE_TTL, EnrolmentMetrics, EnrolmentPorts, MainAuthenticator, MainEnrolment,
};
pub use https::AddressError;
pub use lender::{
    Ended, HttpLenderLink, JoinError, Lender, LenderConfig, LenderError, LenderLink,
    LenderSettings, LentStore, ReadingChannel, StoreError,
};
pub use lending::{
    DEFAULT_MACHINE_CODE_TTL, LendingMetrics, MAX_MACHINES_PER_PERSON, MainLending,
    MainMachineAuthenticator,
};
pub use lent::{LentCopyJanitor, LentSharedSpace, MainLentCopies};
pub use main_link::{MainLink, MainReadiness};
pub use main_socket::TunnelAddressError;
pub use reading::{LentReadingHub, MainLentReader};
pub use receiver::{Held, KeyBundleReceiver, ReceivedBundle};
pub use removal::{
    DELAY_FLOOR, MainClockSkew, MassDeleteStop, RemovalKeeper, RemovalPorts, RemovalSettings,
    RemovalSettingsError, ReplicaLag, clear_old_enrolments,
};
pub use replication::MainReplication;
pub use role::{DataServerRole, EnrolError, Missing, RoleParts, RoleSettings, enrol};
pub use scram::{ScramFailure, verifier as scram_verifier};
pub use standby::{
    LagState, LagWatch, LocalStandby, PgStandby, RebuildReason, SlotProbe, StandbyError,
    StandbyKeeper, StandbyPorts, StandbySample, StandbySettings, StandbyStep,
};
pub use start_check::{MissingKey, OVERRIDE_COMMAND, RotationGateError, check_current_key};
pub use status::{
    CheckIn, CheckInMessage, CheckInSetupError, DataServerHealth, MainCheckIn, MainStatusBoard,
    StatusBook, StatusInputs, StatusSettings,
};
pub use tunnel_client::ReplicationTunnelClient;
