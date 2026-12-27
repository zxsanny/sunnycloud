//! AC-6: an account carrying the deletion mark (its row `deleting`, or its row gone and an `account_deleted` audit
//! row) loses its copies in the next step, also when the mark is first seen after a reconnect. AC-7: rows merely
//! missing, or an audit row naming a live account, erase nothing.

use crate::removal::copy_support::Env;
use crate::removal::support::{
    DAY, Server, audit_deleted, drop_account_rows, files, finalize_deletion, mark_deleting,
    new_account, step,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_marked_account_is_erased_in_the_next_step_online_and_after_a_reconnect() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let online = new_account(&env).await;
    let online_files = files(&env, online, 0x900, 2).await;
    let away = new_account(&env).await;
    let away_files = files(&env, away, 0x910, 2).await;
    let kept = files(&env, env.account, 0x920, 1).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    let before = step(&keeper).await;

    // Act
    mark_deleting(&env, online).await;
    let marked = step(&keeper).await;
    // Offline while the deletion finishes: the replica is behind and the clocks unknown; it reconnects later.
    server.holds.set_behind(true);
    server.holds.set_skew(None);
    finalize_deletion(&env, away).await;
    env.clock.tick(DAY);
    let reconnected = step(&keeper).await;

    // Assert
    assert_eq!(before.accounts_erased, 0);
    assert_eq!(marked.accounts_erased, 1);
    assert_eq!(server.held_of(&online_files).await, 0);
    assert_eq!(reconnected.accounts_erased, 1);
    assert_eq!(server.held_of(&away_files).await, 0);
    assert!(
        !server.owners_file(away).exists(),
        "owners file of a finished deletion stays"
    );
    assert!(
        server.owners_file(online).exists(),
        "owners file dropped while the account row is there"
    );
    assert!(server.holds(kept[0]).await);
    drop((keeper, server));
    env.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rows_missing_without_the_mark_are_delayed_and_counted_and_never_erased() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let vanished = new_account(&env).await;
    let vanished_files = files(&env, vanished, 0xa00, 4).await;
    let live = new_account(&env).await;
    let live_files = files(&env, live, 0xa10, 1).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    drop_account_rows(&env, vanished).await;
    audit_deleted(&env, live).await;

    // Act
    let summary = step(&keeper).await;
    env.clock.tick(31 * DAY);
    let later = step(&keeper).await;

    // Assert
    assert_eq!((summary.accounts_erased, summary.held), (0, true));
    let stop = keeper
        .stop()
        .await
        .expect("stop read")
        .expect("counted towards the stop");
    assert_eq!(stop.count, 4);
    assert_eq!((later.accounts_erased, later.removed), (0, 0));
    assert_eq!(server.held_of(&vanished_files).await, 4);
    assert_eq!(server.held_of(&live_files).await, 1);
    assert!(server.owners_file(vanished).exists());
    drop((keeper, server));
    env.finish().await;
}
