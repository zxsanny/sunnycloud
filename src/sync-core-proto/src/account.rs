use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The signed-in account (`GET /api/v1/accounts/me`), as far as a client needs it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountView {
    pub display_name: String,
    pub root_node_id: Uuid,
    pub quota: QuotaView,
}

/// Bytes. `used` does not count what uploads in progress have reserved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaView {
    pub effective_limit: u64,
    pub used: u64,
}
