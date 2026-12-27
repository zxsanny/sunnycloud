//! ST-04-5 and ST-04-6 (AC-8): account B never reaches account A's blobs: B's scope reads only B's rows and the
//! sweepers (system scope) reach every account. The catalog answer for a foreign id, the forged reference, the
//! per-account pending count and the runtime role without DDL are proved by `rows/catalog.rs`, `rows/pending.rs`,
//! `reader/tamper.rs` and `blobstore/migration.rs`.

use contracts::{BlobRef, Due, GcQueue as _, GcReason, ScrubMode, Scrubber};
use sc_clock::Clock;
use sc_db::Scope;
use uuid::Uuid;

use crate::security::kit::{second_account, store};
use crate::security::support::{Rig, run_to_done};

struct Accounts {
    rig: Rig,
    b: Uuid,
    a_removed: Vec<Uuid>,
    b_kept: BlobRef,
    b_removed: Uuid,
}

async fn schedule(rig: &Rig, account: Uuid, blob_id: Uuid) {
    rig.api
        .run(Scope::Account(account), async |tx| {
            rig.queue
                .schedule_in_tx(tx, blob_id, GcReason::Deleted, Due::Now)
                .await
        })
        .await
        .expect("schedule removal");
}

/// A keeps one blob and removes two; B keeps one and removes one.
async fn accounts() -> Accounts {
    let rig = Rig::new().await;
    let a = rig.account;
    let b = second_account(&rig).await;
    store(&rig, a, &vec![1; 70_000]).await;
    let mut a_removed = Vec::new();
    for seed in 2..4 {
        let blob = store(&rig, a, &vec![seed; 1000]).await;
        schedule(&rig, a, blob.blob_id).await;
        a_removed.push(blob.blob_id);
    }
    let b_kept = store(&rig, b, &vec![4; 70_000]).await;
    let b_removed = store(&rig, b, &vec![5; 1000]).await.blob_id;
    schedule(&rig, b, b_removed).await;
    Accounts {
        rig,
        b,
        a_removed,
        b_kept,
        b_removed,
    }
}

async fn scoped_ids(rig: &Rig, account: Uuid, sql: &'static str) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = rig
        .api
        .run(Scope::Account(account), async |tx| {
            sqlx::query_scalar(sql).fetch_all(tx.conn()).await
        })
        .await
        .expect("scoped read");
    ids.sort();
    ids
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

#[tokio::test(flavor = "multi_thread")]
async fn b_scope_reads_only_b_rows_and_the_sweepers_reach_every_account() {
    // Arrange
    let accounts = accounts().await;
    let rig = &accounts.rig;
    let scrub = rig.scrub(10);

    // Act
    let blobs = scoped_ids(rig, accounts.b, "SELECT id FROM blobs").await;
    let queued = scoped_ids(rig, accounts.b, "SELECT blob_id FROM blob_gc").await;
    let run = scrub
        .scrubber
        .start_run(ScrubMode::Full, None)
        .await
        .expect("scrub run");
    let (scrubbed, _) = run_to_done(scrub.scrubber.as_ref(), &run, 10).await;
    let swept = rig
        .sweeper(None)
        .run_cycle(rig.clock.now_utc())
        .await
        .expect("gc cycle");
    let left = rig.count("SELECT count(*) FROM blobs").await;

    // Assert
    assert_eq!(
        blobs,
        sorted(vec![accounts.b_kept.blob_id, accounts.b_removed])
    );
    assert_eq!(queued, vec![accounts.b_removed]);
    assert_eq!(scrubbed.checked, 2, "the committed blobs of A and B");
    assert_eq!(swept.removed, 3, "the due blobs of A and B");
    assert_eq!(swept.remaining_due, 0);
    assert_eq!(left, 2);
    assert_eq!(accounts.a_removed.len(), 2);
    drop(scrub);
    accounts.rig.finish().await;
}
