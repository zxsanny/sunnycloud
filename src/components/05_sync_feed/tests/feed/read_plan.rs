//! AC-8: the page statement reaches `nodes` through `nodes_feed_idx` and never scans the table. The plan check
//! runs on a 30,000-node account.

use contracts::Cursor;
use sc_db::{Db, Scope};
use sqlx::{AssertSqlSafe, Connection};
use sunnycloud_sync_feed::READ_PAGE_SQL;
use uuid::Uuid;

use crate::read_support::EPOCH;
use crate::stamp::Stamped;
use crate::stamp::account_with_nodes;

const BATCH: i64 = 500;

/// Gives the account `count` folders stamped in batches of 500 (seq 1, 2, ...), moves the counter to match and
/// refreshes the planner statistics the way autovacuum would have.
async fn stamp_in_batches(stamped: &Stamped, count: i64) -> i64 {
    let mut conn = stamped.fixture.owner_conn().await;
    sqlx::query(
        "INSERT INTO nodes (id, account_id, parent_id, kind, name, name_key, name_key_version, created_at, updated_at, seq) \
         SELECT gen_random_uuid(), $1, $2, 'folder', 'n' || g, 'n' || g, 1, 'epoch'::timestamptz, 'epoch'::timestamptz, (g - 1) / $4 + 1 \
         FROM generate_series(1::bigint, $3) g",
    )
    .bind(stamped.account)
    .bind(stamped.root)
    .bind(count)
    .bind(BATCH)
    .execute(&mut conn)
    .await
    .expect("bulk nodes");
    let last = (count - 1) / BATCH + 1;
    sqlx::query("UPDATE account_feeds SET seq = $2 WHERE account_id = $1")
        .bind(stamped.account)
        .bind(last)
        .execute(&mut conn)
        .await
        .expect("move the counter");
    sqlx::query("ANALYZE nodes")
        .execute(&mut conn)
        .await
        .expect("analyze");
    conn.close().await.expect("close owner connection");
    last
}

async fn plan(db: &Db, account: Uuid, at: Cursor) -> String {
    let explain = format!("EXPLAIN (COSTS OFF) {READ_PAGE_SQL}");
    let lines: Vec<String> = db
        .run(Scope::Account(account), async |tx| {
            sqlx::query_scalar(AssertSqlSafe(explain))
                .bind(account)
                .bind(at.epoch)
                .bind(at.seq)
                .bind(BATCH)
                .fetch_all(tx.conn())
                .await
        })
        .await
        .expect("explain");
    lines.join("\n")
}

fn assert_index_plan(plan: &str) {
    assert!(plan.contains("nodes_feed_idx"), "{plan}");
    assert!(!plan.contains("Seq Scan on nodes"), "{plan}");
}

#[tokio::test]
async fn a_catch_up_page_reads_nodes_through_the_feed_index_and_not_by_scanning_them() {
    // Arrange
    let (stamped, _) = account_with_nodes(1).await;
    let last = stamp_in_batches(&stamped, 30_000).await;

    // Act
    let catch_up = plan(
        &stamped.fixture.api,
        stamped.account,
        Cursor {
            epoch: EPOCH,
            seq: last - 3,
        },
    )
    .await;
    let head_read = plan(
        &stamped.fixture.api,
        stamped.account,
        Cursor {
            epoch: EPOCH,
            seq: last,
        },
    )
    .await;

    // Assert
    assert_index_plan(&catch_up);
    assert_index_plan(&head_read);
    stamped.fixture.finish().await;
}
