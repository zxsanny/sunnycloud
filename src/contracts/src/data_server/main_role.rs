//! Ports of the main server role: enrolment, authentication, the copy source and repair intake.

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use super::model::{
    AddedDataServer, DataServerIdentity, DataServerPublicKey, DataServerView, Enrolled, RepairPage,
    WantedPage,
};
use crate::admin::Actor;
use crate::blob::{ByteRange, ByteStream};
use crate::common::Fault;

#[derive(Debug, Error)]
pub enum EnrolmentError {
    /// An unknown, expired or already used join code: one answer, so it reveals nothing.
    #[error("join code not accepted")]
    JoinRefused,
    /// `rotate` or `revoke` of an unknown or revoked data server.
    #[error("not found")]
    NotFound,
    /// The caller may not administer data servers.
    #[error("forbidden")]
    Forbidden,
    /// `add` with a name that is empty or longer than 100 characters after trimming.
    #[error("invalid name")]
    InvalidName,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Adding, joining, listing, rotating and revoking data servers (D9). Main server role only.
#[async_trait]
pub trait DataServerEnrolment: Send + Sync {
    /// Creates a data server waiting for its join; the join code is returned once and never stored.
    async fn add(&self, actor: &Actor, name: &str) -> Result<AddedDataServer, EnrolmentError>;

    /// Exchanges a join code and the data server's public key for its own token. Single use; an expired or
    /// used code is `JoinRefused`.
    async fn join(
        &self,
        join_code: &str,
        public_key: DataServerPublicKey,
    ) -> Result<Enrolled, EnrolmentError>;

    /// Zero or more data servers, revoked ones included.
    async fn list(&self, actor: &Actor) -> Result<Vec<DataServerView>, EnrolmentError>;

    /// Asks for a new token. Nothing is minted here, so no raw token is ever stored: at the data server's next
    /// authenticated contact `DataServerAuthenticator::authenticate` mints it, keeps only its hash as the pending
    /// token and returns it once (`DataServerIdentity::rotated_token`); a pending token never used is minted again
    /// at the following contact. The old token stops working when the new one is first used.
    async fn rotate(&self, actor: &Actor, data_server_id: Uuid) -> Result<(), EnrolmentError>;

    /// Within 5 s nothing more is accepted from its token (AC-21), and its replication login and slot are
    /// removed through `ReplicationAccess`.
    async fn revoke(&self, actor: &Actor, data_server_id: Uuid) -> Result<(), EnrolmentError>;
}

#[derive(Debug, Error)]
pub enum DataServerAuthError {
    /// One variant for every cause: no token, an unknown, revoked or rotated-out token, any other credential.
    #[error("forbidden")]
    Forbidden,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Checked on every data server request and when the replication tunnel opens. Records the last contact.
#[async_trait]
pub trait DataServerAuthenticator: Send + Sync {
    async fn authenticate(&self, bearer: &str) -> Result<DataServerIdentity, DataServerAuthError>;
}

#[derive(Debug, Error)]
pub enum CopySourceError {
    /// The file is not committed or retained here, or it is being uploaded or collected.
    #[error("not available")]
    NotAvailable,
    #[error("range not satisfiable")]
    RangeNotSatisfiable,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// What a data server must hold, and the stored bytes, as the main server hands them out. Bytes leave
/// exactly as stored (encrypted); nothing is decrypted.
#[async_trait]
pub trait CopySource: Send + Sync {
    /// Committed and retained files after `after` in blob id order. A page is never a removal: a file absent
    /// from it is no information about that file.
    async fn wanted(
        &self,
        data_server_id: Uuid,
        after: Option<Uuid>,
        limit: u32,
    ) -> Result<WantedPage, CopySourceError>;

    /// The stored form of one file, whole or one range of it.
    async fn open_stored(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, CopySourceError>;

    /// The files the main server needs repaired after `after` in blob id order: committed files marked unavailable.
    /// Uploads and files being collected are never listed; an unknown, waiting or revoked data server gets an empty
    /// last page.
    async fn needs_repair(
        &self,
        data_server_id: Uuid,
        after: Option<Uuid>,
        limit: u32,
    ) -> Result<RepairPage, CopySourceError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairOutcome {
    /// The candidate passed its check and replaced a damaged or missing file; the unavailable mark is cleared.
    Repaired,
    /// The held file passes its own check, so it was kept and the candidate dropped.
    KeptHeld,
    /// The candidate failed its check; nothing changed.
    Rejected,
}

#[derive(Debug, Error)]
pub enum RepairIntakeError {
    /// The main server does not consider the file damaged: unknown, being uploaded or collected, not marked
    /// unavailable (also when another data server repaired it first), or the data server is not enrolled.
    #[error("not eligible")]
    NotEligible,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// A data server offers a verified copy of a file the main server lacks or found damaged. The main server checks the
/// candidate against its own record (04) and installs it only when it passes and the held file does not.
#[async_trait]
pub trait RepairIntake: Send + Sync {
    async fn offer(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
        body: ByteStream,
    ) -> Result<RepairOutcome, RepairIntakeError>;
}
