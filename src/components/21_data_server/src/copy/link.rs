//! What the copy engine needs from the other machines, and from its own volume's free space. Both are 21's own
//! traits: the link is implemented over HTTPS by the composition (AZ-4516 routes, AZ-4521 wiring), the space gauge
//! over 04's volume ([`StoredSpace`]).

use std::sync::Arc;

use contracts::{
    ByteRange, ByteStream, Fault, Holder, StoredBlobs, VolumeUsage, WantedPage, async_trait,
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
