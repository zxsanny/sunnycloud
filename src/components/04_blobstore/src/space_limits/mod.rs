//! The space limits of the servers (07's `SpaceLimits`): kept in the database, and the main server's handed at once to
//! the space its writer admits files with. A data server reads its own from its replica (21).

mod limit_repo;

use std::sync::Arc;

use contracts::{Fault, SpaceLimit, SpaceLimits, async_trait};
use sc_db::Db;
use uuid::Uuid;

use crate::shared_space::BlobVolumeSpace;

pub struct PgSpaceLimits {
    db: Db,
    space: Arc<BlobVolumeSpace>,
}

impl PgSpaceLimits {
    pub fn new(db: Db, space: Arc<BlobVolumeSpace>) -> Self {
        PgSpaceLimits { db, space }
    }

    pub fn space(&self) -> Arc<BlobVolumeSpace> {
        Arc::clone(&self.space)
    }

    /// Hands the main server's stored limit to its space; at the start of a process, before it admits a file.
    pub async fn load(&self) -> Result<(), Fault> {
        let limits = limit_repo::all(&self.db).await?;
        let own = limits.iter().find(|limit| limit.data_server.is_none());
        self.hold(own.map(|limit| limit.limit_bytes));
        Ok(())
    }

    fn hold(&self, limit: Option<i64>) {
        self.space
            .set_limit(limit.map(|bytes| u64::try_from(bytes).unwrap_or(0)));
    }
}

#[async_trait]
impl SpaceLimits for PgSpaceLimits {
    async fn all(&self) -> Result<Vec<SpaceLimit>, Fault> {
        Ok(limit_repo::all(&self.db).await?)
    }

    async fn main_disk_bytes(&self) -> Result<i64, Fault> {
        let space = self.space();
        let bytes = tokio::task::spawn_blocking(move || space.disk_bytes()).await??;
        Ok(i64::try_from(bytes).unwrap_or(i64::MAX))
    }

    async fn set(&self, data_server: Option<Uuid>, limit: Option<i64>) -> Result<bool, Fault> {
        let known = limit_repo::set(&self.db, data_server, limit).await?;
        if data_server.is_none() {
            self.hold(limit);
        }
        Ok(known)
    }
}
