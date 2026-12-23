//! `SpaceLimits` in memory: knows the main server and one data server.

use std::sync::Mutex;

use contracts::{Fault, SpaceLimit, SpaceLimits, async_trait};
use uuid::Uuid;

pub const DATA_SERVER: Uuid = Uuid::from_u128(0xda7a);
pub const MAIN_DISK: i64 = 4_000_000_000_000;

#[derive(Default)]
pub struct SpaceLimitsDouble(Mutex<Vec<SpaceLimit>>);

#[async_trait]
impl SpaceLimits for SpaceLimitsDouble {
    async fn all(&self) -> Result<Vec<SpaceLimit>, Fault> {
        Ok(self.0.lock().expect("limits").clone())
    }

    async fn main_disk_bytes(&self) -> Result<i64, Fault> {
        Ok(MAIN_DISK)
    }

    async fn set(&self, data_server: Option<Uuid>, limit: Option<i64>) -> Result<bool, Fault> {
        if data_server.is_some_and(|id| id != DATA_SERVER) {
            return Ok(false);
        }
        let mut limits = self.0.lock().expect("limits");
        limits.retain(|item| item.data_server != data_server);
        limits.extend(limit.map(|limit_bytes| SpaceLimit {
            data_server,
            limit_bytes,
        }));
        Ok(true)
    }
}
