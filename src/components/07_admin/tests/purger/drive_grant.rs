//! AZ-4732 AC-1, AC-2 on the purger's side: each walk asks 01 to end the erased account's Google Drive grant before
//! its hooks, and a failing revoke leaves the erase to go on to its finalize. 01's own side (the guarded delete and
//! the revoke at Google) is in 01's `google_drive_erase.rs`.

use std::sync::{Arc, Mutex, PoisonError};

use contracts::{DriveConnectionError, DriveGrantRevoker, Fault, Janitor, async_trait};
use sc_testdb::START;
use sqlx::Connection;
use uuid::Uuid;

use crate::purge_support::probes::{deleted_audits, state};
use crate::purger::walk_support::{Answer, Walker};

/// Records each account it is asked about; fails every call when `fail`.
struct Revoker {
    calls: Mutex<Vec<Uuid>>,
    fail: bool,
}

impl Revoker {
    fn new(fail: bool) -> Arc<Revoker> {
        Arc::new(Revoker {
            calls: Mutex::new(Vec::new()),
            fail,
        })
    }

    fn calls(&self) -> Vec<Uuid> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl DriveGrantRevoker for Revoker {
    async fn revoke_for_erase(&self, account_id: Uuid) -> Result<(), DriveConnectionError> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(account_id);
        if self.fail {
            return Err(DriveConnectionError::Unexpected(Fault::from(
                std::io::Error::other("database down"),
            )));
        }
        Ok(())
    }
}

#[tokio::test]
async fn each_walk_asks_for_the_drive_grant_of_its_account_before_the_hooks() {
    // Arrange
    let walker = Walker::new().await;
    let account = walker.deleting_account().await;
    let revoker = Revoker::new(false);
    let hooks = walker.hooks(vec![vec![Answer::Left(1)]], std::time::Duration::ZERO);
    let purger = walker
        .purger(hooks)
        .with_drive_grants(revoker.clone() as Arc<dyn DriveGrantRevoker>);

    // Act
    let stats = purger.run_cycle(START).await.expect("cycle");

    // Assert
    assert_eq!(stats.processed, 1);
    assert_eq!(revoker.calls(), vec![account]);
    let mut conn = walker.fixture().await;
    assert_eq!(state(&mut conn, account).await, None);
    conn.close().await.expect("close");
    walker.finish().await;
}

#[tokio::test]
async fn a_failed_revoke_is_logged_and_the_erase_still_finalizes() {
    // Arrange
    let walker = Walker::new().await;
    let account = walker.deleting_account().await;
    let revoker = Revoker::new(true);
    let hooks = walker.hooks(vec![vec![]], std::time::Duration::ZERO);
    let purger = walker
        .purger(hooks)
        .with_drive_grants(revoker.clone() as Arc<dyn DriveGrantRevoker>);

    // Act
    let stats = purger.run_cycle(START).await.expect("cycle");

    // Assert
    assert_eq!(stats.processed, 1);
    assert_eq!(revoker.calls(), vec![account]);
    let mut conn = walker.fixture().await;
    assert_eq!(state(&mut conn, account).await, None);
    assert_eq!(deleted_audits(&mut conn, account).await, 1);
    conn.close().await.expect("close");
    walker.finish().await;
}
