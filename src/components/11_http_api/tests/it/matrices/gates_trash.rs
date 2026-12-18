//! Per-account fake of 02's trash port (see [`super::gates`]): a node the caller does not own is `NotFound`.

use contracts::*;
use uuid::Uuid;

use super::gates::Gate;
use crate::harness::recording::RecordingTrash;

#[contracts::async_trait]
impl TreeTrash for Gate<RecordingTrash> {
    /// No id of the caller's: the port lists the caller's own trash.
    async fn list_trash(
        &self,
        account: Uuid,
        after: Option<&str>,
        limit: u32,
    ) -> Result<TrashPage, TrashError> {
        self.inner.list_trash(account, after, limit).await
    }

    async fn restore_from_trash(
        &self,
        account: Uuid,
        node_id: Uuid,
    ) -> Result<TrashRestored, TrashError> {
        if !self.admit("TreeTrash::restore_from_trash", account, &[node_id]) {
            return Err(TrashError::NotFound);
        }
        self.inner.restore_from_trash(account, node_id).await
    }
}
