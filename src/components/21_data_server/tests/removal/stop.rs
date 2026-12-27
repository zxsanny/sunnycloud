//! AC-3: the mass-deletion stop at the threshold of distinct user files, previews and transcodes not counted, kept
//! across a restart; with AC-6, account erasure during a stop. AC-4: a release on one data server. Keeping the files
//! of a stop.

use crate::removal::copy_support::Env;
use crate::removal::support::{DAY, Server, files, mark_deleting, new_account, step, sweep};

#[tokio::test(flavor = "multi_thread")]
async fn the_stop_comes_at_the_threshold_only_without_derived_files_and_survives_a_restart() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let users = files(&env, env.account, 0x300, 4).await;
    let derived = files(&env, env.account, 0x310, 3).await;
    // A file the main server keeps, so its view is never empty (AC-5).
    let anchor = files(&env, env.account, 0x320, 1).await;
    env.derived(derived[0], "preview").await;
    env.derived(derived[1], "transcode").await;
    env.derived(derived[2], "thumb").await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    sweep(&env, &users[..3]).await;
    sweep(&env, &derived).await;
    let below = step(&keeper).await;
    let stop_below = keeper.stop().await.expect("stop read");

    // Act
    sweep(&env, &users[3..]).await;
    let at = step(&keeper).await;
    let restarted = server.keeper(&env);
    env.clock.tick(31 * DAY);
    let later = step(&restarted).await;

    // Assert
    assert!(
        !below.held && stop_below.is_none(),
        "stopped below the threshold"
    );
    assert!(at.held);
    let stop = restarted
        .stop()
        .await
        .expect("stop read")
        .expect("stop kept");
    assert_eq!(stop.count, 4);
    assert_eq!((later.removed, later.held), (0, true));
    assert_eq!(
        server.held_of(&users).await + server.held_of(&derived).await,
        7
    );
    assert!(server.holds(anchor[0]).await);
    drop((restarted, keeper, server));
    env.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_erased_during_a_stop_which_stays_and_its_files_do_not_count() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let users = files(&env, env.account, 0x400, 4).await;
    let other = new_account(&env).await;
    let erased = files(&env, other, 0x410, 2).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    // Three user files gone and the other account's two: erased, not counted, so no stop yet.
    sweep(&env, &users[..3]).await;
    mark_deleting(&env, other).await;
    sweep(&env, &erased).await;
    let first = step(&keeper).await;
    let stop_after_erasure = keeper.stop().await.expect("stop read");
    sweep(&env, &users[3..]).await;
    step(&keeper).await;
    let late = new_account(&env).await;
    let late_files = files(&env, late, 0x420, 2).await;
    server.copy_all(&env).await;
    mark_deleting(&env, late).await;

    // Act
    let during = step(&keeper).await;

    // Assert
    assert_eq!(first.accounts_erased, 1);
    assert_eq!(server.held_of(&erased).await, 0);
    assert!(stop_after_erasure.is_none(), "erased files counted");
    assert_eq!((during.accounts_erased, during.held), (1, true));
    assert_eq!(server.held_of(&late_files).await, 0);
    let stop = keeper.stop().await.expect("stop read").expect("stop stays");
    assert_eq!(stop.count, 4);
    assert_eq!(server.held_of(&users).await, 4);
    drop((keeper, server));
    env.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_release_on_one_data_server_removes_its_due_copies_only() {
    // Arrange
    let env = Env::new().await;
    let one = Server::new(&env, "one").await;
    let two = Server::new(&env, "two").await;
    let users = files(&env, env.account, 0x500, 5).await;
    let anchor = files(&env, env.account, 0x510, 1).await;
    one.copy_all(&env).await;
    two.copy_all(&env).await;
    let (keeper_one, keeper_two) = (one.keeper(&env), two.keeper(&env));
    sweep(&env, &users[..4]).await;
    step(&keeper_one).await;
    step(&keeper_two).await;
    env.clock.tick(30 * DAY + DAY);
    sweep(&env, &users[4..]).await;
    step(&keeper_one).await;
    step(&keeper_two).await;

    // Act
    let released = keeper_one.release().await.expect("release");
    let after_one = step(&keeper_one).await;
    let after_two = step(&keeper_two).await;

    // Assert
    assert!(released);
    assert_eq!((after_one.removed, after_one.held), (4, false));
    assert_eq!(one.held_of(&users[..4]).await, 0);
    assert!(one.holds(users[4]).await, "a copy not yet due waits");
    assert_eq!((after_two.removed, after_two.held), (0, true));
    assert_eq!(two.held_of(&users).await, 5);
    assert_eq!(one.held_of(&anchor).await, 1);
    assert!(keeper_two.stop().await.expect("stop read").is_some());
    drop((keeper_one, keeper_two, one, two));
    env.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn keeping_the_files_of_a_stop_ends_it_and_keeps_them_for_good() {
    // Arrange
    let env = Env::new().await;
    let server = Server::new(&env, "ds").await;
    let users = files(&env, env.account, 0x600, 4).await;
    let anchor = files(&env, env.account, 0x610, 1).await;
    server.copy_all(&env).await;
    let keeper = server.keeper(&env);
    sweep(&env, &users).await;
    step(&keeper).await;

    // Act
    let kept = keeper.keep_files().await.expect("keep");
    env.clock.tick(31 * DAY);
    let later = step(&keeper).await;

    // Assert
    assert_eq!(kept, 4);
    assert!(keeper.stop().await.expect("stop read").is_none());
    assert_eq!((later.removed, later.held), (0, false));
    assert_eq!(
        server.held_of(&users).await + server.held_of(&anchor).await,
        5
    );
    drop((keeper, server));
    env.finish().await;
}
