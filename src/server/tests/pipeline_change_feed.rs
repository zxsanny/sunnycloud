//! AZ-3658 (E-22/p06), flow F7 through the real `sunnycloud serve` binary on PostgreSQL 18 over HTTP: a commit
//! wakes a held poll (AC-1), the single smoke that a real commit over HTTP wakes a parked poll. The empty page
//! after a wait, the resync reasons, revocation and SIGTERM of held polls and the concurrent commits are proved by
//! the 05_sync_feed and 02_tree component tests.
//!
//! The poll asserted as held is first proven parked: `max_holds_per_principal` is 1. AC-1 sets
//! `feed_safety_recheck` above its 5 s bound, so only the notifier can deliver the change in time (Risk 1).

mod pipeline_support;
mod root_support;
mod serve_support;

use std::time::{Duration, Instant};

use pipeline_support::feed::{Page, answer, split};
use pipeline_support::{File, Pipeline, WITHIN, uuid_of};

const ONE_HOLD: (&str, &str) = ("max_holds_per_principal", "1");
const BOUND: Duration = Duration::from_secs(5);
const HOLD_SECONDS: u64 = 25;

#[tokio::test(flavor = "multi_thread")]
async fn ac1_a_commit_by_device_a_wakes_device_b_within_5_s_with_the_latest_state_and_the_new_head()
{
    // Arrange
    let pipeline = Pipeline::start(&[ONE_HOLD, ("feed_safety_recheck", "30s")]).await;
    let folder = pipeline.folder("ac1");
    let device_b = pipeline.stack.device_token(&pipeline.account).await;
    let cursor = pipeline.head_as(&device_b);
    let poll = pipeline.park(&device_b, &cursor, HOLD_SECONDS);
    let file = File::new("from-a.txt", 5000, 101);

    // Act
    let sent = Instant::now();
    let (node, revision) = pipeline.publish_small(folder, &file, None);
    let (woken, at) = answer(poll, WITHIN);

    // Assert
    let page = Page::of(&woken);
    assert!(
        at.duration_since(sent) < BOUND,
        "woken after {:?}",
        at.duration_since(sent)
    );
    assert_eq!(page.items.len(), 1, "{:?}", page.items);
    let item = &page.items[0];
    let current = pipeline.node(node);
    assert_eq!(uuid_of(item, "node_id"), node);
    assert_eq!(uuid_of(item, "revision_id"), revision);
    assert_eq!(item["state"], "live");
    assert_eq!(item["name"], file.name.as_str());
    assert_eq!(item["size"].as_u64(), Some(file.bytes.len() as u64));
    assert_eq!(item["content_hash"], current["content_hash"]);
    assert_eq!(page.next_cursor, pipeline.head_as(&device_b));
    assert_eq!(
        split(&page.next_cursor).1,
        item["seq"].as_u64().expect("a seq")
    );
    pipeline.finish().await;
}
