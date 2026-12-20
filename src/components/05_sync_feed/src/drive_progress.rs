//! The in-process `DriveImportNotifier` (AZ-4725): one broadcast channel for the whole process, as
//! `InProcessThumbNotifier` for previews. 03 announces a Google Drive run's progress; every realtime socket
//! subscribes and keeps its own account's. Each announcement is the whole picture, so a socket that falls behind goes
//! on with the newest.

use std::sync::Arc;

use contracts::{DriveImportNotifier, DriveImportProgress, DriveImportSubscription, async_trait};
use tokio::sync::broadcast::{self, error::RecvError};

/// Announcements kept for a slow subscriber; one that falls further behind goes on with the newest.
pub const DRIVE_PROGRESS_CAPACITY: usize = 64;

pub struct InProcessDriveImportNotifier {
    sender: broadcast::Sender<Arc<DriveImportProgress>>,
}

impl InProcessDriveImportNotifier {
    pub fn new() -> Arc<Self> {
        Self::with_capacity(DRIVE_PROGRESS_CAPACITY)
    }

    pub fn with_capacity(capacity: usize) -> Arc<Self> {
        Arc::new(InProcessDriveImportNotifier {
            sender: broadcast::channel(capacity).0,
        })
    }
}

impl DriveImportNotifier for InProcessDriveImportNotifier {
    /// No subscriber is not an error: nobody has a page open.
    fn notify(&self, progress: DriveImportProgress) {
        let _heard = self.sender.send(Arc::new(progress)).is_ok();
    }

    fn subscribe(&self) -> Box<dyn DriveImportSubscription> {
        Box::new(Subscription {
            receiver: self.sender.subscribe(),
        })
    }
}

struct Subscription {
    receiver: broadcast::Receiver<Arc<DriveImportProgress>>,
}

#[async_trait]
impl DriveImportSubscription for Subscription {
    async fn next(&mut self) -> Arc<DriveImportProgress> {
        loop {
            match self.receiver.recv().await {
                Ok(progress) => return progress,
                // Each announcement is the whole picture: the next one makes good the ones missed.
                Err(RecvError::Lagged(_)) => {}
                // The notifier is gone: nothing will ever be announced again.
                Err(RecvError::Closed) => std::future::pending().await,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use contracts::{DriveImportProgress, DriveRunState};
    use uuid::Uuid;

    use super::*;

    fn announce(files_done: u64) -> DriveImportProgress {
        DriveImportProgress {
            account: Uuid::from_u128(1),
            run: Uuid::from_u128(2),
            state: DriveRunState::Running,
            failure: None,
            files_total: 10,
            files_done,
            bytes_total: 10,
            bytes_done: files_done,
            free_bytes: None,
            time_left: None,
            skipped: 0,
            first_skipped: Vec::new(),
        }
    }

    #[tokio::test]
    async fn every_subscriber_hears_what_is_announced_after_it_subscribed_and_a_lag_skips_to_the_newest()
     {
        // Arrange
        let notifier = InProcessDriveImportNotifier::with_capacity(2);
        notifier.notify(announce(0));
        let (mut early, mut late) = (notifier.subscribe(), notifier.subscribe());

        // Act
        for files_done in 1..=4 {
            notifier.notify(announce(files_done));
        }
        let heard = early.next().await.files_done;
        let next = early.next().await.files_done;
        let newest = late.next().await;

        // Assert: a capacity of 2 keeps the last two; the first heard is 3, never the one before subscribing.
        assert_eq!((heard, next), (3, 4));
        assert_eq!(newest.files_done, 3);
    }
}
