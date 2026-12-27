//! AC-1: a copy is removed only once the delay passed on the data server's own clock. AC-2: a file the main server
//! keeps again stays, without a new transfer.

use std::time::Duration;

use contracts::GcReason;

use crate::removal::copy_support::Env;
use crate::removal::support::{DAY, Server, files, step, sweep};

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_removed_only_once_its_own_delay_passed_whatever_the_main_clock_says() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let ids = files(&env, env.account, 0x100, 2).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    server.holds.set_skew(Some(Duration::from_secs(59 * 60)));
    sweep(&env, &ids[..1]).await;
    let first = step(&keeper).await;
    env.clock.tick(30 * DAY - Duration::from_secs(1));
    let early = step(&keeper).await;
    let held_early = server.holds(ids[0]).await;

    // Act
    env.clock.tick(Duration::from_secs(1));
    let due = step(&keeper).await;

    // Assert
    assert_eq!(
        (first.removed, early.removed, first.held, early.held),
        (0, 0, false, false)
    );
    assert!(held_early, "removed before its delay");
    assert_eq!(due.removed, 1);
    assert!(!server.holds(ids[0]).await);
    assert!(server.holds(ids[1]).await, "a kept file stays");
    drop((keeper, server));
    env.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_copy_whose_file_is_back_stays_and_is_not_transferred_again() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let ids = files(&env, env.account, 0x200, 2).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    // Collected at once is gone; deleted and kept for the retention time is still kept.
    env.queue(ids[0], GcReason::DerivedRemoved).await;
    env.queue(ids[1], GcReason::Deleted).await;
    step(&keeper).await;
    env.db
        .admin_exec(&format!(
            "DELETE FROM blob_gc WHERE blob_id = '{0}'; UPDATE blobs SET state = 'committed' WHERE id = '{0}'",
            ids[0]
        ))
        .await;
    server.ds.link.clear_ranges();

    // Act
    step(&keeper).await;
    env.clock.tick(31 * DAY);
    let later = step(&keeper).await;
    server.copy_all(&env).await;

    // Assert
    assert_eq!(later.removed, 0);
    assert_eq!(server.held_of(&ids).await, 2);
    assert!(server.ds.link.fetched_ids().is_empty(), "transferred again");
    drop((keeper, server));
    env.finish().await;
}
