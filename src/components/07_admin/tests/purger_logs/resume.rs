//! IT-07-10 (AZ-3820 AC-2, AZ-3825 AC-2, NFT-RES-30): a 500-file account (100 files every day) with its jobs and
//! derived rows; one round per position where the first call fails (each hook of 06, 02, 03, 08, 05, 07a, then
//! `finalize_deletion`), and one round where the cycle is dropped mid-step and a fresh purger instance on a fresh pool
//! takes over. Each failure is one ERROR line with the account id and the position and no row data; the purge resumes
//! without further errors; the account stays `deleting` until the finalize; the end is clean with one
//! `account_deleted`.

use std::sync::Arc;

use contracts::Janitor;
use sc_clock::{Clock, SystemClock};
use sqlx::{Connection, PgConnection};
use tokio::sync::Notify;

use crate::purge_support::probes::{
    MAX_CYCLES, deleted_audits, drain, files_left, rows_of, state, total,
};
use crate::purge_support::recording::{Fault, Log, RecordedAccounts, failed_calls, record_hooks};
use crate::purge_support::seed::{self, NAME_MARKER};
use crate::purge_support::world::{HOOK_NAMES, MEDIA_POSITION, PurgeWorld, Wiring};
use crate::purger_logs::capture;

/// Two batches of the hooks every day.
fn files() -> usize {
    sc_testdb::everyday_or_full(100, 500)
}

/// What one round left behind: the account, whether the purge finished and the state once the failure had fired.
struct Round {
    position: usize,
    expected: &'static str,
    target: seed::Seeded,
    gone: bool,
    state_after_failure: Option<Option<String>>,
}

/// One round with the first call at `position` failing; `HOOK_NAMES.len()` is the finalize.
async fn failing_round(
    world: &PurgeWorld,
    wiring: &Wiring,
    conn: &mut PgConnection,
    position: usize,
    expected: &'static str,
) -> Round {
    let target = seed::account(world, seed::files(files())).await;
    world.request_deletion(target.account).await;
    let log = Log::default();
    let fault = (position < HOOK_NAMES.len()).then_some((position, Fault::FailNext));
    let hooks = record_hooks(wiring.hooks.clone(), &log, fault);
    let accounts =
        RecordedAccounts::wrap(wiring.accounts.clone(), &log, position == HOOK_NAMES.len());
    let purger = world.purger(accounts, hooks, world.api.clone());
    let sweeper = world.sweeper(wiring);
    let mut state_after_failure = None;
    let mut gone = false;
    for _ in 0..MAX_CYCLES {
        purger
            .run_cycle(world.clock.now_utc())
            .await
            .expect("purger cycle");
        if state_after_failure.is_none() && failed_calls(&log.calls()) > 0 {
            state_after_failure = Some(state(conn, target.account).await);
        }
        if state(conn, target.account).await.is_none() {
            gone = true;
            break;
        }
        sweeper
            .run_cycle(world.clock.now_utc())
            .await
            .expect("gc cycle");
    }
    Round {
        position,
        expected,
        target,
        gone,
        state_after_failure,
    }
}

/// `it_07_10_a_failure_at_the_share_hook_is_logged_and_the_purge_resumes` and the same for the tree, transfer,
/// media (AZ-3825 AC-2: 08 is the fourth hook of the v1.0 list, the log names its 0-based index, 3), feed and
/// quota hooks and for the finalize: one round per position on one world, each round with an account of its
/// own (the log lines, rows and audit events are read per account).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_07_10_a_failure_at_each_hook_and_at_finalize_is_logged_and_the_purge_resumes() {
    // Arrange
    capture::install();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    let world = PurgeWorld::new(clock).await;
    let wiring = world.wiring(world.api.clone()).await;
    let mut conn = world.fixture().await;
    let cases = [
        (0, "hook position 0"),
        (1, "hook position 1"),
        (2, "hook position 2"),
        (MEDIA_POSITION, "hook position 3"),
        (4, "hook position 4"),
        (5, "hook position 5"),
        (6, "finalize (position 6)"),
    ];

    // Act
    let mut rounds = Vec::new();
    for (position, expected) in cases {
        rounds.push(failing_round(&world, &wiring, &mut conn, position, expected).await);
    }

    // Assert
    for round in rounds {
        let case = format!("position {}", round.position);
        let account = round.target.account;
        assert!(
            round.gone,
            "{case}: the account is not gone after {MAX_CYCLES} cycles"
        );
        assert_eq!(
            round.state_after_failure,
            Some(Some("deleting".to_owned())),
            "{case}: the failure did not fire or the account left deleting early"
        );
        let left = rows_of(&mut conn, account).await;
        assert_eq!(total(&left), 0, "{case}: {left:?}");
        assert_eq!(
            files_left(&world, &round.target.blobs),
            0,
            "{case}: files left"
        );
        assert_eq!(
            deleted_audits(&mut conn, account).await,
            1,
            "{case}: account_deleted events"
        );
        let lines = capture::of_account(account);
        let errors = capture::at_level(&lines, "error");
        assert_eq!(errors.len(), 1, "{case}: {errors:#?}");
        assert!(errors[0].contains(round.expected), "{case}: {}", errors[0]);
        assert!(!errors[0].contains(NAME_MARKER), "{case}: {}", errors[0]);
    }
    conn.close().await.expect("close");
    world.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_07_10_a_cycle_dropped_mid_step_is_finished_by_a_fresh_purger() {
    // Arrange
    capture::install();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    let world = PurgeWorld::new(clock).await;
    let wiring = world.wiring(world.api.clone()).await;
    let target = seed::account(&world, seed::files(files())).await;
    world.request_deletion(target.account).await;
    let entered = Arc::new(Notify::new());
    let log = Log::default();
    let hooks = record_hooks(
        wiring.hooks.clone(),
        &log,
        Some((1, Fault::HangAfterNext(entered.clone()))),
    );
    let stuck = world.purger(wiring.accounts.clone(), hooks, world.api.clone());

    // Act
    // A cycle may end before it reaches the armed hook without any fault: its time budget is spent on a loaded
    // runner, or a step is skipped for a row another transaction holds. The next cycle continues the purge with a
    // fresh budget, so the arrangement runs cycles until one enters the hang.
    let mut hung = false;
    for _ in 0..MAX_CYCLES {
        let cycle = stuck.run_cycle(world.clock.now_utc());
        tokio::pin!(cycle);
        tokio::select! {
            _ = &mut cycle => {}
            () = entered.notified() => {
                hung = true;
            }
        }
        if hung {
            break;
        }
    }
    assert!(hung, "no cycle reached the hang in {MAX_CYCLES} cycles");
    drop(stuck);
    let mut conn = world.fixture().await;
    let state_after_drop = state(&mut conn, target.account).await;
    let fresh = world.wiring(world.new_pool().await).await;
    let purger = world.purger(
        fresh.accounts.clone(),
        fresh.hooks.clone(),
        fresh.db.clone(),
    );
    drain(&world, &purger, &world.sweeper(&fresh), target.account).await;

    // Assert
    assert_eq!(state_after_drop.as_deref(), Some("deleting"));
    let left = rows_of(&mut conn, target.account).await;
    assert_eq!(total(&left), 0, "{left:?}");
    assert_eq!(files_left(&world, &target.blobs), 0);
    assert_eq!(deleted_audits(&mut conn, target.account).await, 1);
    let lines = capture::of_account(target.account);
    assert_eq!(capture::at_level(&lines, "error").len(), 0, "{lines:#?}");
    conn.close().await.expect("close");
    world.finish().await;
}
