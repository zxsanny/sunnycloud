//! AC-4 and AC-7: the ledger runs inside the caller's transaction. A successful reserve holds the row lock to the
//! end of that transaction; release and adjust commit, or roll back to a savepoint or with the transaction,
//! together. Concurrent transactions use separate pool connections.

use crate::support;

use std::time::{Duration, Instant};

use contracts::QuotaLedger;
use sc_db::{Db, DbError, RunError, Scope};
use sqlx::Connection;
use support::{GIB, Harness, MIB, account_with_quota, ledger, quota_row};
use tokio::sync::oneshot;
use uuid::Uuid;

const HOLD: Duration = Duration::from_millis(500);
const HEAD_START: Duration = Duration::from_millis(100);

#[derive(Debug)]
struct Abort;

async fn hold_reservation(
    db: Db,
    account: Uuid,
    commit: bool,
    reserved: oneshot::Sender<Instant>,
) -> Result<(), RunError<Abort>> {
    db.run(Scope::Account(account), async |tx| {
        ledger(10 * GIB)
            .reserve(tx, account, GIB)
            .await
            .expect("reserve in A");
        // The hold starts here: the sleep below cannot end before this instant plus HOLD.
        reserved.send(Instant::now()).expect("test is waiting");
        tokio::time::sleep(HOLD).await;
        if commit { Ok(()) } else { Err(Abort) }
    })
    .await
}

/// How long after A took the row lock B got its answer, and B's reserved total, after A ended by commit or rollback.
async fn second_reserve_after(harness: &Harness, commit: bool) -> (Duration, i64) {
    let mut conn = harness.fixture_conn().await;
    let account = Uuid::new_v4();
    account_with_quota(&mut conn, account, Some(10 * GIB), 0, 0).await;
    let db = harness.api_with_pool(4).await;
    let (reserved_tx, reserved_rx) = oneshot::channel();
    let first = tokio::spawn(hold_reservation(db.clone(), account, commit, reserved_tx));
    let held_since = reserved_rx.await.expect("A reserved");
    tokio::time::sleep(HEAD_START).await;

    let second = db
        .run(Scope::Account(account), async |tx| {
            Ok::<_, DbError>(ledger(10 * GIB).reserve(tx, account, GIB).await)
        })
        .await
        .expect("transaction B")
        .expect("reserve in B");
    let waited = held_since.elapsed();

    let first = first.await.expect("task A");
    assert_eq!(first.is_ok(), commit);
    assert_eq!(quota_row(&mut conn, account).await.2, second.reserved_bytes);
    conn.close().await.expect("close fixture connection");
    drop(db);
    (waited, second.reserved_bytes)
}

/// `second_reserve_waits_for_a_rollback_and_only_it_is_counted` and
/// `second_reserve_waits_for_a_commit_and_both_are_counted`: one account each on one database, one after the other.
#[tokio::test]
async fn second_reserve_waits_for_the_first_to_end_and_counts_it_only_after_a_commit() {
    // Arrange
    let harness = Harness::new().await;

    // Act
    let (rollback_waited, rollback_reserved) = second_reserve_after(&harness, false).await;
    let (commit_waited, commit_reserved) = second_reserve_after(&harness, true).await;

    // Assert
    assert!(rollback_waited >= HOLD, "a rollback: {rollback_waited:?}");
    assert_eq!(
        rollback_reserved, GIB,
        "a rollback: only the second is counted"
    );
    assert!(commit_waited >= HOLD, "a commit: {commit_waited:?}");
    assert_eq!(commit_reserved, 2 * GIB, "a commit: both are counted");
    harness.finish().await;
}

#[derive(Clone, Copy)]
enum End {
    Commit,
    SavepointRollback,
    Abort,
}

/// Release and adjust in one transaction that ends as `end` says, with a reader sampling the row meanwhile.
/// Returns the final row and every `used + reserved` the reader saw.
async fn commit_shaped_calls(harness: &Harness, end: End) -> ((Option<i64>, i64, i64), Vec<i64>) {
    let mut conn = harness.fixture_conn().await;
    let account = Uuid::new_v4();
    account_with_quota(&mut conn, account, Some(10 * MIB), 0, 10 * MIB).await;
    let mut reader = harness.fixture_conn().await;
    let sampler = tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..60 {
            let (_, used, reserved) = quota_row(&mut reader, account).await;
            seen.push(used + reserved);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        reader.close().await.expect("close sampler connection");
        seen
    });

    let outcome = harness
        .api
        .run(Scope::Account(account), async |tx| {
            let ledger = ledger(GIB);
            match end {
                End::SavepointRollback => {
                    let inner = tx
                        .savepoint(async |tx| {
                            ledger
                                .release_reservation(tx, account, 10 * MIB)
                                .await
                                .expect("release");
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            ledger
                                .adjust_used(tx, account, 10 * MIB)
                                .await
                                .expect("adjust");
                            Err::<(), _>(DbError::Other("rolled back".to_owned()))
                        })
                        .await;
                    assert!(inner.is_err());
                    Ok(())
                }
                End::Commit | End::Abort => {
                    ledger
                        .release_reservation(tx, account, 10 * MIB)
                        .await
                        .expect("release");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    ledger
                        .adjust_used(tx, account, 10 * MIB)
                        .await
                        .expect("adjust");
                    if matches!(end, End::Abort) {
                        Err(Abort)
                    } else {
                        Ok(())
                    }
                }
            }
        })
        .await;
    assert_eq!(outcome.is_ok(), !matches!(end, End::Abort));
    let seen = sampler.await.expect("sampler");
    let row = quota_row(&mut conn, account).await;
    conn.close().await.expect("close fixture connection");
    (row, seen)
}

/// `commit_applies_release_and_adjust_together`, `savepoint_rollback_undoes_release_and_adjust` and
/// `aborted_transaction_undoes_release_and_adjust`: one account each on one database, one after the other.
#[tokio::test]
async fn release_and_adjust_apply_together_on_commit_and_are_undone_by_a_savepoint_rollback_or_an_abort()
 {
    // Arrange
    let harness = Harness::new().await;

    // Act
    let (commit_row, commit_seen) = commit_shaped_calls(&harness, End::Commit).await;
    let (savepoint_row, savepoint_seen) =
        commit_shaped_calls(&harness, End::SavepointRollback).await;
    let (abort_row, abort_seen) = commit_shaped_calls(&harness, End::Abort).await;

    // Assert
    assert_eq!(commit_row, (Some(10 * MIB), 10 * MIB, 0), "a commit");
    assert!(
        commit_seen.iter().all(|total| *total <= 10 * MIB),
        "a commit: {commit_seen:?}"
    );
    assert_eq!(
        savepoint_row,
        (Some(10 * MIB), 0, 10 * MIB),
        "a savepoint rollback"
    );
    assert!(
        savepoint_seen.iter().all(|total| *total <= 10 * MIB),
        "a savepoint rollback: {savepoint_seen:?}"
    );
    assert_eq!(
        abort_row,
        (Some(10 * MIB), 0, 10 * MIB),
        "an aborted transaction"
    );
    assert!(
        abort_seen.iter().all(|total| *total <= 10 * MIB),
        "an aborted transaction: {abort_seen:?}"
    );
    harness.finish().await;
}
