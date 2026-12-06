//! What the copy engine needs from the other machines, and from its own volume's free space. Both are 21's own
//! traits: the link is implemented over HTTPS by the composition (AZ-4516 routes, AZ-4521 wiring), the space gauge
//! over 04's volume ([`StoredSpace`]). The link also carries the repair exchange (AZ-4515): the main server's repair
//! needs, and this data server's verified copy offered as a repair in pieces (AZ-4516).

use std::sync::Arc;

use contracts::{
    ByteRange, ByteStream, Fault, Holder, PieceOutcome, RepairPage, StoredBlobs, VolumeUsage,
    WantedPage, async_trait,
};
use thiserror::Error;
use uuid::Uuid;

use crate::fault;

#[derive(Debug, Error)]
pub enum LinkError {
    /// The machine cannot be reached (no connection, a timeout, a gateway error).
    #[error("unreachable")]
    Unreachable,
    /// The machine refused this data server's credential (revoked, rotated out, or enrolled under an older database).
    #[error("credential refused")]
    Refused,
    /// The holder does not hand this file out (not held there, being uploaded or collected).
    #[error("not available")]
    NotAvailable,
    #[error("range not satisfiable")]
    RangeNotSatisfiable,
    /// This link cannot reach that holder at all.
    #[error("unknown holder")]
    UnknownHolder,
    /// The main server does not take this repair: it does not consider the file damaged (also when another data
    /// server repaired it first), or the file is being uploaded or collected (`RepairIntakeError::NotEligible`).
    #[error("not eligible")]
    NotEligible,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// The data server's link: the main server's wanted list for this data server, and stored bytes by file id and byte
/// range from a holder the wanted list named. The credential and the data server id travel inside the link.
#[async_trait]
pub trait CopyLink: Send + Sync {
    /// One page of the wanted list after `after`, at most `limit` files (`CopySource::wanted`).
    async fn wanted(&self, after: Option<Uuid>, limit: u32) -> Result<WantedPage, LinkError>;

    /// One byte range of a file's stored bytes from `holder` (`CopySource::open_stored` on that holder).
    async fn open_range(
        &self,
        holder: Holder,
        blob_id: Uuid,
        range: ByteRange,
    ) -> Result<ByteStream, LinkError>;

    /// One page of the files the main server needs repaired after `after`, at most `limit` (`CopySource::needs_repair`).
    async fn repair_needs(&self, after: Option<Uuid>, limit: u32) -> Result<RepairPage, LinkError>;

    /// Sends one piece of this data server's stored bytes of `blob_id` (`stored_len` bytes in all) as a repair, whose
    /// first byte is at `offset` (`RepairIntake::offer_piece`). The main server answers how many bytes it holds, or the
    /// decision once the last piece arrived; a piece is at most `CopySettings::piece_size` bytes.
    async fn offer_repair_piece(
        &self,
        blob_id: Uuid,
        stored_len: u64,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, LinkError>;
}

/// Reads the data server volume's usage (held copies, copies waiting for removal included, and free bytes). The
/// engine asks once per page of the wanted list.
#[async_trait]
pub trait SpaceGauge: Send + Sync {
    async fn usage(&self) -> Result<VolumeUsage, Fault>;
}

/// The production gauge: 04's `StoredBlobs::volume_usage` on the data server's own volume.
pub struct StoredSpace(pub Arc<dyn StoredBlobs>);

#[async_trait]
impl SpaceGauge for StoredSpace {
    async fn usage(&self) -> Result<VolumeUsage, Fault> {
        self.0
            .volume_usage()
            .await
            .map_err(|error| fault::caused("volume usage not read", None, error))
    }
}
