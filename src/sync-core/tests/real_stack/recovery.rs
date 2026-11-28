//! IT-13-16 (AC-7 of AZ-3971: a lost commit answer heals to one revision) and IT-13-12 (AC-5: a poll across a
//! database restore is told to resync, and the resync reads the head before any listing).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use sync_core::{HttpSyncClient, SyncApi, SyncError};
use sync_core_proto::{CommitOutcome, Cursor, NodeKind};
use uuid::Uuid;

use crate::stack_support::{
    DeviceToken, Entry, Match, NullProgress, Proxy, Rule, SeededSource, eventually, hashed_seeded,
    via,
};
use crate::{Run, begin, feed_support, list_all, new_key, store, upload_request, work_folder};

const COMMIT: Match = Match::Exact("/api/v1/commits");
const START: Match = Match::Exact("/api/v1/uploads");
const SIZE: u64 = 5 * 1024 * 1024;
const POLL_DEADLINE: Duration = Duration::from_secs(240);
const RESTORE_DUMP: &str = "it-13-12";

/// What the lost-commit leg left: the outcome, the revision and node counts added, and the proxy entries.
struct Healed {
    outcome: Result<CommitOutcome, SyncError>,
    revisions: u64,
    nodes: u64,
    entries: Vec<Entry>,
    key: Uuid,
}

async fn upload_with_lost_answer(
    run: &Run,
    proxy: &Proxy,
    api: &HttpSyncClient,
    parent: Uuid,
    name: &str,
    seed: u64,
    base: Option<Uuid>,
) -> Healed {
    let before = run.ctl.table_rows().await;
    proxy.arm(Rule::DropAnswer {
        method: "POST",
        path: COMMIT,
        times: 1,
    });
    let from = proxy.len();
    let key = new_key();
    let request = upload_request(
        parent,
        name,
        SeededSource::new(seed, SIZE),
        hashed_seeded(seed, SIZE),
        base,
        key,
    );
    let outcome = api.upload(request, store(), Arc::new(NullProgress)).await;
    proxy.disarm();
    let after = run.ctl.table_rows().await;
    let count =
        |table: &str| after[table].as_u64().unwrap_or(0) - before[table].as_u64().unwrap_or(0);
    Healed {
        outcome,
        revisions: count("revisions"),
        nodes: count("nodes"),
        entries: proxy.entries().into_iter().skip(from).collect(),
        key,
    }
}

/// The checks both legs share: the commit answer was dropped once, then one `start_upload` with the same key
/// and not one block byte.
fn assert_recovered(healed: &Healed) -> Uuid {
    let dropped = healed
        .entries
        .iter()
        .position(|entry| entry.is("POST", COMMIT) && entry.fault == Some("answer dropped"))
        .expect("the commit answer was dropped");
    let after = &healed.entries[dropped + 1..];
    let block_bytes: usize = after
        .iter()
        .filter(|entry| entry.method == "PUT" && entry.path.contains("/blocks/"))
        .map(|entry| entry.request_bytes)
        .sum();
    let restarts: Vec<_> = after
        .iter()
        .filter(|entry| entry.is("POST", START))
        .collect();
    assert_eq!(block_bytes, 0, "0 block bytes re-sent");
    assert_eq!(restarts.len(), 1, "one start_upload after the lost answer");
    assert_eq!(
        restarts[0].request_json()["client_key"],
        json!(healed.key.to_string()),
        "the same client_key"
    );
    assert!(
        after.iter().all(|entry| !entry.is("POST", COMMIT)),
        "the commit is not sent again"
    );
    assert_eq!(healed.revisions, 1, "1 revision");
    match healed.outcome {
        Ok(CommitOutcome::NothingToSend { revision_id }) => revision_id,
        ref other => panic!("a lost commit answer heals to NothingToSend, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_16_a_lost_commit_answer_heals_to_one_revision() {
    // Arrange
    let run = begin(
        "IT-13-16",
        "it_13_16_a_lost_commit_answer_heals_to_one_revision",
    )
    .await;
    let token = run.token("it-13-16").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let api = via(&proxy, DeviceToken::new(&token)).await;
    let work = work_folder(&api, "it-13-16").await.node_id;
    let first = upload_request(
        work,
        "existing.bin",
        SeededSource::new(0x1601, SIZE),
        hashed_seeded(0x1601, SIZE),
        None,
        new_key(),
    );
    let Ok(CommitOutcome::Published {
        node_id: existing,
        revision_id: rev1,
    }) = api.upload(first, store(), Arc::new(NullProgress)).await
    else {
        panic!("the first revision is published");
    };

    // Act
    let edit =
        upload_with_lost_answer(&run, &proxy, &api, work, "existing.bin", 0x1602, Some(rev1)).await;
    let brand_new =
        upload_with_lost_answer(&run, &proxy, &api, work, "brand-new.bin", 0x1603, None).await;
    let (items, _) = list_all(&api, work).await;

    // Assert
    run.case.note_text(proxy.log_text());
    let edited = assert_recovered(&edit);
    let created = assert_recovered(&brand_new);
    assert_eq!(edit.nodes, 0, "(A) no new node");
    assert_eq!(brand_new.nodes, 1, "(B) one new node, no conflict copy");
    let files: Vec<_> = items
        .iter()
        .filter(|item| item.kind == NodeKind::File)
        .collect();
    assert_eq!(
        files.len(),
        2,
        "existing.bin and brand-new.bin only: {files:?}"
    );
    let current = |name: &str| {
        files
            .iter()
            .find(|item| item.name == name)
            .and_then(|item| item.current_revision)
    };
    assert_eq!(
        current("existing.bin"),
        Some(edited),
        "(A) the node's revision is the healed one"
    );
    assert_ne!(edited, rev1);
    assert!(files.iter().any(|item| item.node_id == existing));
    assert_eq!(
        current("brand-new.bin"),
        Some(created),
        "(B) the live file at the name"
    );
    run.case.measure(
        "it_13_16",
        json!({"a_revisions": edit.revisions, "b_revisions": brand_new.revisions, "b_nodes": brand_new.nodes}),
    );
    run.case.pass();
}

/// `count` feed changes in `parent`: one folder each (a batch commit is one change for all its files).
async fn changes(api: &HttpSyncClient, parent: Uuid, count: u64) {
    for n in 0..count {
        api.create_folder(parent, &format!("change-{n:04}"))
            .await
            .unwrap_or_else(|error| panic!("feed change {n}: {error}"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_12_a_poll_across_a_restore_is_told_to_resync_and_reads_the_head_first() {
    // Arrange
    let run = begin(
        "IT-13-12",
        "it_13_12_a_poll_across_a_restore_is_told_to_resync_and_reads_the_head_first",
    )
    .await;
    let token = run.token("it-13-12").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let api = via(&proxy, DeviceToken::new(&token)).await;
    let work = work_folder(&api, "it-13-12").await.node_id;
    run.ctl
        .call("db-restore", json!({"op": "dump", "name": RESTORE_DUMP}))
        .await;
    let start = api.head_cursor().await.expect("head").seq;
    changes(&api, work, 500u64.saturating_sub(start)).await;
    let head = api.head_cursor().await.expect("head after the changes");
    assert!(
        head.seq >= 500,
        "the account's feed reached seq 500: {head:?}"
    );
    let cursor = Cursor::new(head.epoch, 500);
    let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());

    // Act
    let poller = async {
        let deadline = Instant::now() + POLL_DEADLINE;
        let mut at = cursor;
        loop {
            assert!(
                Instant::now() < deadline,
                "no ResyncRequired within {POLL_DEADLINE:?}"
            );
            match api.poll_changes(at, Duration::from_secs(30), None).await {
                Ok(page) => at = page.next_cursor,
                Err(SyncError::ResyncRequired { reason }) => return (reason, at),
                Err(error) => {
                    run.case.note_error("poll_changes", &error);
                    errors
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(error.to_string());
                }
            }
        }
    };
    let restorer = async {
        let held = || {
            proxy.entries().iter().any(|entry| {
                entry.method == "GET" && entry.path == "/api/v1/changes" && entry.status.is_none()
            })
        };
        eventually(Duration::from_secs(60), "a held poll", held).await;
        let restored = Instant::now();
        run.ctl
            .call("process-kill", json!({"service": "api", "op": "kill"}))
            .await;
        run.ctl
            .call("db-restore", json!({"op": "load", "name": RESTORE_DUMP}))
            .await;
        run.ctl
            .call("process-kill", json!({"service": "api", "op": "start"}))
            .await;
        run.ctl.wait_ready().await;
        restored.elapsed()
    };
    let ((reason, polled_at), restore_took) = tokio::join!(poller, restorer);
    let resync_from = proxy.len();
    // The core has no resync of its own: the host reads the head, then lists (F14). This is the host helper the
    // fake-based feed tests use, so the order checked here is that helper's, against the real server.
    let (new_head, top) = feed_support::resync(&api).await;
    let (inside, _) = list_all(&api, work).await;

    // Assert
    let entries: Vec<Entry> = proxy.entries().into_iter().skip(resync_from).collect();
    run.case.note_text(proxy.log_text());
    let head_at = entries
        .iter()
        .position(|entry| entry.path == "/api/v1/changes/head")
        .expect("the helper read the head");
    let list_at = entries
        .iter()
        .position(|entry| entry.path.ends_with("/children"))
        .expect("the helper listed");
    assert!(
        head_at < list_at,
        "head_cursor before the first list_children"
    );
    assert!(
        top.items.iter().any(|item| item.node_id == work),
        "the folder made before the dump is back"
    );
    assert!(
        inside.is_empty(),
        "the 500 changes after the dump are gone: {} items",
        inside.len()
    );
    assert!(
        new_head.seq < cursor.seq || new_head.epoch != cursor.epoch,
        "the head is before the cursor"
    );
    run.case.measure(
        "it_13_12",
        json!({
            "cursor": format!("{}.{}", cursor.epoch, cursor.seq),
            "polled_at": format!("{}.{}", polled_at.epoch, polled_at.seq),
            "reason": format!("{reason:?}"),
            "new_head": format!("{}.{}", new_head.epoch, new_head.seq),
            "restore_ms": restore_took.as_millis() as u64,
            "errors_while_down": errors.lock().unwrap_or_else(PoisonError::into_inner).len(),
        }),
    );
    run.case.pass();
}
