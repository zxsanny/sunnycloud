//! What the removal keeper needs to know about the other machines before it removes anything (D12, AC-8). Both are
//! 21's own traits: the replica lag is implemented by AZ-4518, the main server's clock as the link last saw it by
//! AZ-4516 and AZ-4521. An answer that cannot be had holds removals.

use std::time::Duration;

use contracts::async_trait;

/// Whether this data server's replica of the main database is behind (AZ-4518 measures it). While it is, nothing is
/// taken as gone and nothing is removed; account erasure still runs.
#[async_trait]
pub trait ReplicaLag: Send + Sync {
    /// `true` when the replica is behind, and when that cannot be told (unknown counts as behind).
    async fn behind(&self) -> bool;
}

/// How far the main server's clock is from this data server's, as the link last saw it.
#[async_trait]
pub trait MainClockSkew: Send + Sync {
    /// The difference either way; `None` when the link has not seen the main server's clock, which holds removals.
    async fn skew(&self) -> Option<Duration>;
}
