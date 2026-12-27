//! AC-5: an empty, partial or unreadable view of the main server marks nothing. AC-8: clocks too far apart or a
//! replica behind hold removals, and never account erasure.

use std::time::Duration;

use crate::removal::copy_support::Env;
use crate::removal::support::{DAY, Server, files, mark_deleting, new_account, step, sweep};

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_partial_or_unreadable_view_marks_nothing_as_gone() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let ids = files(&env, env.account, 0x700, 3).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    let unreadable = env.db.api().await;
    unreadable.close().await;
    let blind = server.keeper_on(&env, unreadable);
    sweep(&env, &ids[..1]).await;

    // Act
    server.holds.set_behind(true);
    let partial = step(&keeper).await;
    server.holds.set_behind(false);
    let failed = step(&blind).await;
    env.clock.tick(31 * DAY);
    let first_seen = step(&keeper).await;
    sweep(&env, &ids[1..]).await;
    env.clock.tick(31 * DAY);
    let empty = step(&keeper).await;

    // Assert
    assert_eq!((partial.held, partial.removed), (true, 0));
    assert_eq!((failed.held, failed.removed), (true, 0));
    // Seen gone for the first time only once the view was whole: it waits its delay from then.
    assert_eq!((first_seen.held, first_seen.removed), (false, 0));
    assert_eq!((empty.held, empty.removed), (true, 0));
    assert_eq!(server.held_of(&ids).await, 3);
    drop((blind, keeper, server));
    env.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn clocks_apart_or_a_replica_behind_hold_removals_but_not_account_erasure() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let ids = files(&env, env.account, 0x800, 1).await;
    let other = new_account(&env).await;
    let erased = files(&env, other, 0x810, 2).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    sweep(&env, &ids).await;
    step(&keeper).await;
    env.clock.tick(31 * DAY);

    // Act
    server.holds.set_skew(Some(Duration::from_secs(61 * 60)));
    let skewed = step(&keeper).await;
    server.holds.set_skew(None);
    let unknown = step(&keeper).await;
    server.holds.set_skew(Some(Duration::from_secs(61 * 60)));
    server.holds.set_behind(true);
    mark_deleting(&env, other).await;
    let both = step(&keeper).await;
    server.holds.set_skew(Some(Duration::from_secs(60 * 60)));
    server.holds.set_behind(false);
    let clear = step(&keeper).await;

    // Assert
    assert_eq!((skewed.held, skewed.removed), (true, 0));
    assert_eq!((unknown.held, unknown.removed), (true, 0));
    assert_eq!(
        (both.held, both.removed, both.accounts_erased),
        (true, 0, 1)
    );
    assert_eq!(server.held_of(&erased).await, 0);
    assert_eq!((clear.held, clear.removed), (false, 1));
    assert!(!server.holds(ids[0]).await);
    drop((keeper, server));
    env.finish().await;
}
