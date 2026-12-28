//! AC-69 (component part): real concurrent transactions on one account, each writing a node
//! and stamping as its last statement, some rolling back. One pooled connection per writer.

use std::sync::Arc;

use contracts::{FeedStamp, Seq, TouchedNodes};
use sc_db::{Db, RunError, Scope};
use sqlx::Connection;
use sunnycloud_sync_feed::PgFeedStamp;
use tokio::sync::Barrier;
use uuid::Uuid;

use crate::feed::stamp::Attempt;
use crate::feed::support::{Fixture, account_with_feed, insert_folders, root_node};

const WRITERS: usize = 50;
const ROLLBACK_EVERY: usize = 5;

#[derive(Clone)]
pub struct Writer {
    pub db: Db,
    pub account: Uuid,
    root: Uuid,
}

impl Writer {
    pub async fn transaction(&self, commit: bool) -> Result<Seq, RunError<Attempt>> {
        self.db
            .run(Scope::Account(self.account), async |tx| {
                let node = insert_folders(tx.conn(), self.account, self.root, 1).await?;
                let seq = PgFeedStamp
                    .stamp(tx, self.account, TouchedNodes(node))
                    .await?;
                if commit {
                    Ok(seq)
                } else {
                    Err(Attempt::Rollback)
                }
            })
            .await
    }
}

pub async fn one_account(pool_max: u32) -> (Fixture, Writer) {
    let fixture = Fixture::with_pool_max(pool_max).await;
    let mut conn = fixture.owner_conn().await;
    let account = Uuid::new_v4();
    account_with_feed(&mut conn, account, 1).await;
    let root = root_node(&mut conn, account).await;
    conn.close().await.expect("close owner connection");
    let writer = Writer {
        db: fixture.api.clone(),
        account,
        root,
    };
    (fixture, writer)
}

/// Fails the test on anything but a commit or the deliberate rollback: a deadlock, a serialization failure or any
/// other error reaching a caller.
pub fn committed(result: Result<Seq, RunError<Attempt>>) -> Option<Seq> {
    match result {
        Ok(seq) => Some(seq),
        Err(RunError::Closure(Attempt::Rollback)) => None,
        Err(RunError::Closure(Attempt::Failed(error))) => panic!("stamp failed: {error}"),
        Err(RunError::Closure(Attempt::Db(error))) | Err(RunError::Db(error)) => {
            panic!("database failure reached the caller: {error}")
        }
    }
}

async fn assert_gapless(fixture: &Fixture, writer: &Writer, seqs: &mut [Seq]) {
    seqs.sort_unstable();
    let count = i64::try_from(seqs.len()).expect("count fits");
    let expected: Vec<Seq> = (1..=count).collect();
    assert_eq!(seqs, expected.as_slice(), "committed stamps are 1..=N");
    let mut conn = fixture.owner_conn().await;
    let counter: i64 = sqlx::query_scalar("SELECT seq FROM account_feeds WHERE account_id = $1")
        .bind(writer.account)
        .fetch_one(&mut conn)
        .await
        .expect("read the counter");
    let node_seqs: Vec<i64> =
        sqlx::query_scalar("SELECT seq FROM nodes WHERE account_id = $1 AND seq > 0 ORDER BY seq")
            .bind(writer.account)
            .fetch_all(&mut conn)
            .await
            .expect("read node seqs");
    conn.close().await.expect("close owner connection");
    assert_eq!(counter, count);
    assert_eq!(
        node_seqs, expected,
        "each committed node carries its own seq"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fifty_writers_over_a_hundred_rounds_with_rollbacks_stamp_each_integer_once() {
    // Arrange
    let rounds = sc_testdb::everyday_or_full(10, 100);
    let (fixture, writer) = one_account(WRITERS as u32).await;
    let mut seqs = Vec::new();
    let mut rolled_back = 0;

    // Act
    for round in 0..rounds {
        let barrier = Arc::new(Barrier::new(WRITERS));
        let tasks: Vec<_> = (0..WRITERS)
            .map(|index| {
                let (writer, barrier) = (writer.clone(), barrier.clone());
                let commit = !(round * WRITERS + index).is_multiple_of(ROLLBACK_EVERY);
                tokio::spawn(async move {
                    barrier.wait().await;
                    writer.transaction(commit).await
                })
            })
            .collect();
        for task in tasks {
            match committed(task.await.expect("writer task")) {
                Some(seq) => seqs.push(seq),
                None => rolled_back += 1,
            }
        }
    }

    // Assert
    assert_eq!(rolled_back, rounds * WRITERS / ROLLBACK_EVERY);
    assert_eq!(seqs.len(), rounds * WRITERS - rolled_back);
    assert_gapless(&fixture, &writer, &mut seqs).await;
    drop(writer);
    fixture.finish().await;
}
