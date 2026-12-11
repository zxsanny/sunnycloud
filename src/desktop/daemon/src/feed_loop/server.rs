use std::future::Future;
use std::time::Duration;

use sync_core::{HttpSyncClient, SyncApi, SyncError};
use sync_core_proto::{ChangePage, Cursor};

/// The calls of sync-core about the feed.
pub trait FeedServer: Send + Sync + 'static {
    /// A poll that is dropped loses nothing.
    fn poll_changes(
        &self,
        cursor: Cursor,
        wait: Duration,
    ) -> impl Future<Output = Result<ChangePage, SyncError>> + Send;

    fn head_cursor(&self) -> impl Future<Output = Result<Cursor, SyncError>> + Send;
}

impl FeedServer for HttpSyncClient {
    async fn poll_changes(&self, cursor: Cursor, wait: Duration) -> Result<ChangePage, SyncError> {
        SyncApi::poll_changes(self, cursor, wait, None).await
    }

    async fn head_cursor(&self) -> Result<Cursor, SyncError> {
        SyncApi::head_cursor(self).await
    }
}
