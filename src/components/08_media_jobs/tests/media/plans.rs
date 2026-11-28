//! AC-4 (PT-08-1): with 100,000 queued jobs over two lanes, the claim candidate query walks `jobs_claim_idx`
//! in `(priority, available_at)` order without a sort, and the per-account queued count uses `jobs_queued_idx`.
//! The plan is read as the schema owner here and as the API role in system scope in `system_scope_repo.rs`.
//!
//! The rows are bulk-inserted by the superuser with foreign-key triggers off: the plan depends on the data of the
//! indexed columns, and 100,000 real revisions would only slow the seeding. The foreign keys are proven in `keys.rs`.

use sqlx::{AssertSqlSafe, Connection};

use crate::plans_support::{
    THRESHOLD, assert_claim_plan, assert_count_plan, claim_sql, count_sql, explain, seed_queue,
};

#[tokio::test]
async fn seeding_gives_100000_queued_jobs_over_two_lanes() {
    // Arrange
    let queue = seed_queue().await;
    let mut conn = queue.fixture.owner_conn().await;

    // Act
    let lanes: Vec<(String, i64)> = sqlx::query_as(
        "SELECT lane, count(*) FROM jobs WHERE status = 'queued' GROUP BY lane ORDER BY lane",
    )
    .fetch_all(&mut conn)
    .await
    .expect("count by lane");

    // Assert
    assert_eq!(
        lanes,
        [("image".to_owned(), 50_000), ("video".to_owned(), 50_000)]
    );
    conn.close().await.expect("close owner connection");
    queue.fixture.finish().await;
}

#[tokio::test]
async fn the_claim_candidate_query_walks_the_claim_index_in_order_on_both_lanes() {
    // Arrange
    let queue = seed_queue().await;
    let mut conn = queue.fixture.owner_conn().await;

    // Act
    let image = explain(&mut conn, &claim_sql("image")).await;
    let video = explain(&mut conn, &claim_sql("video")).await;

    // Assert
    assert_claim_plan(&image, "image");
    assert_claim_plan(&video, "video");
    conn.close().await.expect("close owner connection");
    queue.fixture.finish().await;
}

#[tokio::test]
async fn the_per_account_queued_count_uses_the_queued_index() {
    // Arrange
    let queue = seed_queue().await;
    let mut conn = queue.fixture.owner_conn().await;

    // Act
    let plan = explain(&mut conn, &count_sql(queue.account)).await;
    let counted: i64 = sqlx::query_scalar(AssertSqlSafe(count_sql(queue.account)))
        .fetch_one(&mut conn)
        .await
        .expect("run the count");

    // Assert
    assert_count_plan(&plan);
    assert_eq!(counted, THRESHOLD + 1);
    conn.close().await.expect("close owner connection");
    queue.fixture.finish().await;
}
