//! ST-13-3 (AC-9 of AZ-3971): a malicious server is contained. On the scripted fake: a 302 to `https://evil.test/`
//! and to a second host that records what reaches it, `ServerInfo` with `small_file_max = 2^63`,
//! `batch_max_entries = 0`, `max_lanes = 0` and a negative `longpoll_max_wait`, a feed page whose
//! `next_cursor.seq` is `u64::MAX`, and a lookup answer that claims a hash the client never asked about (which
//! would make a phone count an asset as backed up). Each case ends in a typed error (or the documented clamp)
//! within 2 s, with no panic, no `Authorization` header at the other host, and at most 64 MiB allocated while it
//! runs.
//!
//! One test in its own binary, so nothing else allocates while a case is measured; heap bytes are counted at the
//! allocator, as in `03_transfer/tests/download_memory.rs`.

mod connect_support;
mod feed_support;
mod request_support;
mod support;
mod tree_support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use connect_support::{connect_to_info, with};
use feed_support::{connected, page, page_answer};
use serde_json::json;
use support::{Answer, Route, Script};
use sync_core::{ConnectError, SyncApi, SyncError};
use sync_core_proto::{Cursor, ResyncReason};

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

impl Counting {
    fn grew(size: usize) {
        let now = LIVE.fetch_add(size, Ordering::SeqCst) + size;
        PEAK.fetch_max(now, Ordering::SeqCst);
    }
}

// SAFETY: every call is forwarded unchanged to the system allocator; the counters only observe sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Counting::grew(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Counting::grew(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        Counting::grew(new_size);
        LIVE.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const WITHIN: Duration = Duration::from_secs(2);
const ALLOCATION_LIMIT: usize = 64 << 20;

/// Runs one case; returns its value, how long it took and the most heap it held above the start.
async fn measured<T>(case: impl Future<Output = T>) -> (T, Duration, usize) {
    let start = LIVE.load(Ordering::SeqCst);
    PEAK.store(start, Ordering::SeqCst);
    let started = Instant::now();
    let value = tokio::time::timeout(WITHIN * 5, case)
        .await
        .expect("the case hangs");
    let took = started.elapsed();
    let peak = PEAK.load(Ordering::SeqCst).saturating_sub(start);
    (value, took, peak)
}

fn contained(what: &str, took: Duration, peak: usize) {
    println!(
        "ST-13-3 {what}: {} ms, {peak} bytes allocated at most",
        took.as_millis()
    );
    assert!(took <= WITHIN, "{what} took {took:?}");
    assert!(peak <= ALLOCATION_LIMIT, "{what} allocated {peak} bytes");
}

#[tokio::test]
async fn st_13_3_a_malicious_server_is_contained() {
    // Arrange
    let redirects = Script::new()
        .on(
            Route::RootNode,
            Answer::redirect("https://evil.test/api/v1/nodes/root"),
        )
        .on(
            Route::RootNode,
            Answer::redirect("{catcher}/api/v1/nodes/root"),
        );
    let (redirected, redirect_fixture) = tree_support::connected(redirects).await;
    let numbers = [
        ("small_file_max", json!(1u64 << 63)),
        ("batch_max_entries", json!(0)),
        ("max_lanes", json!(0)),
        ("longpoll_max_wait", json!(-30)),
    ];
    let at = Cursor::new(1, 100);
    let far = Cursor::new(1, u64::MAX);
    let feed = Script::new()
        .on(Route::Changes, page_answer(&page(Vec::new(), far, true)))
        .on(
            Route::Changes,
            Answer::problem_with("resync_required", 410, "Resync required")
                .extra("reason", json!("cursor_ahead")),
        );
    let (poller, feed_fixture) = connected(feed).await;
    let claimed = Script::new().on(
        Route::LookupRevisions,
        Answer::json(
            200,
            &json!([tree_support::lookup_item(1), tree_support::lookup_item(7)]),
        ),
    );
    let (looker, _lookup_fixture) = tree_support::connected(claimed).await;
    let asked = [tree_support::file_hash(1), tree_support::file_hash(2)];

    // Act
    let (followed, redirect_took, redirect_peak) =
        measured(async { [redirected.root_node().await, redirected.root_node().await] }).await;
    let mut refused = Vec::new();
    for (field, value) in numbers {
        let (result, took, peak) = measured(connect_to_info(&with(field, value.clone()))).await;
        refused.push((field, value, result.err(), took, peak));
    }
    let (pages, feed_took, feed_peak) = measured(async {
        let first = poller.poll_changes(at, Duration::from_secs(1), None).await;
        let next = first.as_ref().map_or(at, |page| page.next_cursor);
        let second = poller
            .poll_changes(next, Duration::from_secs(1), None)
            .await;
        (first, second)
    })
    .await;
    let (lookup, lookup_took, lookup_peak) = measured(looker.lookup_revisions(&asked)).await;

    // Assert
    for result in &followed {
        assert!(
            matches!(result, Err(SyncError::Unexpected { .. })),
            "a redirect is a typed error: {result:?}"
        );
    }
    assert!(
        redirect_fixture.catcher_requests().is_empty(),
        "the redirect is not followed"
    );
    assert!(
        !redirect_fixture.catcher_saw_authorization(),
        "0 Authorization headers at the other host"
    );
    assert_eq!(
        tree_support::seen(&redirect_fixture, Route::RootNode).len(),
        2,
        "each call sent once, to its own host only"
    );
    contained("the redirects", redirect_took, redirect_peak);
    for (field, value, error, took, peak) in &refused {
        let expected = if *field == "longpoll_max_wait" {
            "server_info"
        } else {
            field
        };
        assert_eq!(
            error,
            &Some(ConnectError::ProtocolMismatch { what: expected }),
            "{field} = {value}"
        );
        contained(field, *took, *peak);
    }
    let (first, second) = pages;
    let first = first.expect("a page whose cursor is u64::MAX is kept as the server sent it");
    assert_eq!(
        first.next_cursor, far,
        "the cursor is the server's, never incremented"
    );
    assert_eq!(
        second,
        Err(SyncError::ResyncRequired {
            reason: ResyncReason::CursorAhead
        }),
        "the next poll from that cursor ends typed"
    );
    let targets: Vec<String> = tree_support::seen(&feed_fixture, Route::Changes)
        .iter()
        .map(|request| request.target.clone())
        .collect();
    assert!(
        targets[1].contains(&format!("cursor=1.{}", u64::MAX)),
        "{targets:?}"
    );
    contained("the u64::MAX cursor", feed_took, feed_peak);
    assert_eq!(
        lookup,
        Err(SyncError::ProtocolViolation {
            detail: "lookup answer names a hash that was not asked"
        }),
        "a claimed hash that was not asked refuses the whole answer"
    );
    contained("the claimed lookup hash", lookup_took, lookup_peak);
}
