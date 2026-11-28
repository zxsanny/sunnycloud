//! IT-13-3 (AC-1 of AZ-3971: a large upload publishes with the local hash and finishes in constant time),
//! IT-13-5 (AC-2: a download resumes at a verified boundary) and IT-13-18 (AC-8: `cancel()` and bounded memory).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sync_core::{HashCheckpoint, HttpSyncClient, SyncApi, SyncError};
use sync_core_proto::{CommitOutcome, RevisionRef};

use crate::stack_support::{
    AckClock, BLOCK, DeviceToken, DiskFile, Match, NullProgress, Proxy, Rule, SeededSource, direct,
    ds09, hashed_seeded, rss_bytes, via,
};
use crate::{CountingSink, Run, begin, new_key, store, upload_request, work_folder};

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
/// IT-13-18: RSS bound of the client process during a 5 GiB upload.
const RSS_LIMIT: u64 = 150 * 1000 * 1000;
const FINISH_LIMIT: Duration = Duration::from_secs(2);

/// DS-09 uploaded by `api` into a new folder; `(node, revision, finish after the last 204, upload time)`.
async fn upload_ds09(
    run: &Run,
    api: &HttpSyncClient,
    folder: &str,
) -> (RevisionRef, Duration, Duration) {
    let ds = ds09(&run.env.results);
    let work = work_folder(api, folder).await;
    let key = new_key();
    let progress = AckClock::new(ds.size);
    let request = upload_request(
        work.node_id,
        "ds-09-big-file-5g.bin",
        DiskFile::open(&ds.path),
        ds.hashed.clone(),
        None,
        key,
    );
    let started = Instant::now();
    let outcome = api
        .upload(request, store(), progress.clone())
        .await
        .unwrap_or_else(|error| panic!("DS-09 upload: {error}"));
    let finished = Instant::now();
    let CommitOutcome::Published {
        node_id,
        revision_id,
    } = outcome
    else {
        panic!("a new 5 GiB file is Published, not {outcome:?}");
    };
    let last_ack = progress.last_ack().expect("every block was acknowledged");
    let reference = RevisionRef {
        revision_id,
        node_id,
        content_hash: ds.file_hash,
        size: ds.size,
        client_meta: None,
    };
    (reference, finished - last_ack, finished - started)
}

fn mb_per_s(bytes: u64, took: Duration) -> f64 {
    bytes as f64 / 1e6 / took.as_secs_f64().max(1e-9)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_3_a_5_gib_upload_is_published_with_the_local_hash() {
    // Arrange
    let run = begin(
        "IT-13-3",
        "it_13_3_a_5_gib_upload_is_published_with_the_local_hash",
    )
    .await;
    let token = run.token("it-13-3").await;
    let api = direct(&run.env, DeviceToken::new(&token)).await;
    let ds = ds09(&run.env.results);
    let hash_store = store();
    let hash_started = Instant::now();
    let hashed = api
        .hash_file(
            DiskFile::open(&ds.path),
            None,
            Arc::new(NullProgress),
            HashCheckpoint {
                store: hash_store,
                local_key: "ds-09".to_owned(),
                commit_id: new_key(),
            },
        )
        .await
        .expect("hash_file of DS-09");
    let hash_took = hash_started.elapsed();

    // Act
    let (reference, finish, took) = upload_ds09(&run, &api, "it-13-3").await;
    let view = api
        .get_revision(reference.revision_id)
        .await
        .expect("the published revision");

    // Assert
    assert_eq!(
        hashed.file_hash, ds.file_hash,
        "hash_file equals the generator's hash"
    );
    assert_eq!(
        view.content_hash, hashed.file_hash,
        "the server's file hash is the local BLAKE3"
    );
    assert_eq!(view.size, ds.size);
    assert_eq!(view.blocklist, hashed.block_hashes);
    let finish_ms = finish.as_millis() as u64;
    run.case
        .measure("hash_file_ms", Value::from(hash_took.as_millis() as u64));
    run.case
        .measure("upload_ms", Value::from(took.as_millis() as u64));
    run.case
        .measure("upload_mb_per_s", json!(mb_per_s(ds.size, took)));
    run.case.measure(
        "finish_after_last_204_ms_unshaped",
        json!({"value": finish_ms, "bound_ms": FINISH_LIMIT.as_millis() as u64, "informational": true}),
    );
    run.case.not_run(
        "IT-13-3/5GiB-finish-shape-wan",
        "NO-SERVICE",
        &format!(
            "the bound (<= 2 s from the last block's 204 to Published) is set under shape-wan; the core stack \
             declares no WAN shaper (NET_ADMIN, reference host). Measured unshaped, informational: {finish_ms} ms"
        ),
    );
    run.case.not_run(
        "IT-13-3/50GiB",
        "C-LARGE",
        "DS-10 (50 GiB sparse-hybrid) needs the C-LARGE self-hosted runner with blobs-large (>= 200 GiB); \
         this host has none",
    );
    run.case.pass_with(
        "5 GiB functional legs; the finish bound under shape-wan and DS-10 are NOT-RUN rows in not-run.csv",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_5_a_reset_download_resumes_at_a_verified_boundary() {
    // Arrange
    let run = begin(
        "IT-13-5",
        "it_13_5_a_reset_download_resumes_at_a_verified_boundary",
    )
    .await;
    let token = run.token("it-13-5").await;
    let uploader = direct(&run.env, DeviceToken::new(&token)).await;
    let (reference, _, _) = upload_ds09(&run, &uploader, "it-13-5").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let reader = via(&proxy, DeviceToken::new(&token)).await;
    let reset_at = reference.size / 2 + MIB;
    proxy.arm(Rule::ResetConnectionAt {
        path: Match::Suffix("/content"),
        bytes: reset_at,
    });
    let sink = CountingSink::new();

    // Act
    let started = Instant::now();
    let mut calls = 0;
    let verified = loop {
        calls += 1;
        match reader
            .download(&reference, sink.clone(), sink.next_offset())
            .await
        {
            Ok(verified) => break verified,
            Err(error) if calls < 4 => run.case.note_error("download", &error),
            Err(error) => panic!("the download did not finish after {calls} calls: {error}"),
        }
    };
    let took = started.elapsed();

    // Assert
    let entries = proxy.entries();
    run.case.note_text(proxy.log_text());
    let reset = entries
        .iter()
        .find(|entry| entry.fault == Some("connection reset"))
        .expect("the proxy reset the connection once");
    let after: u64 = entries
        .iter()
        .filter(|entry| entry.seq > reset.seq && entry.path.ends_with("/content"))
        .map(|entry| entry.range_len())
        .sum();
    let writes = sink.writes();
    let blocks = reference.size.div_ceil(BLOCK);
    let contiguous = writes
        .iter()
        .scan(0u64, |next, (offset, len)| {
            let ok = *offset == *next;
            *next = offset + len;
            Some(ok)
        })
        .all(|ok| ok);
    assert_eq!(
        verified.file_hash, reference.content_hash,
        "Verified{{file_hash == content_hash}}"
    );
    assert_eq!(
        writes.len() as u64,
        blocks,
        "each block reaches the sink once"
    );
    assert!(contiguous, "blocks reach the sink in order, none twice");
    assert_eq!(sink.next_offset(), reference.size);
    assert_eq!(sink.finishes().last(), Some(&true));
    assert!(
        after <= reference.size / 2 + BLOCK,
        "bytes requested after the reset: {after}, bound {}",
        reference.size / 2 + BLOCK
    );
    run.case.measure(
        "it_13_5_unshaped",
        json!({
            "reset_at_byte": reset_at,
            "requested_after_reset": after,
            "bound": reference.size / 2 + BLOCK,
            "download_calls": calls,
            "sink_writes": writes.len(),
            "download_ms": took.as_millis() as u64,
            "informational": true,
        }),
    );
    run.case.not_run(
        "IT-13-5/shape-flaky",
        "NO-SERVICE",
        &format!(
            "shape-flaky (a TCP reset armed by e2e-ctl through iptables) is not part of the core stack. The \
             functional part ran with the suite's fault proxy resetting the client connection at {reset_at} bytes \
             (not shape-flaky, informational): {after} bytes requested after the reset (bound {}), {} blocks each \
             once, Verified",
            reference.size / 2 + BLOCK,
            writes.len()
        ),
    );
    run.case.pass_with(
        "functional part only (the suite proxy's reset, unshaped, informational); IT-13-5/shape-flaky is NOT-RUN",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_18_cancel_ends_three_uploads_within_a_second() {
    // Arrange
    let run = begin(
        "IT-13-18",
        "it_13_18_cancel_ends_three_uploads_within_a_second",
    )
    .await;
    let token = run.token("it-13-18").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let api = via(&proxy, DeviceToken::new(&token)).await;
    let work = work_folder(&api, "it-13-18").await;
    let requests: Vec<_> = (0..3u64)
        .map(|n| {
            let seed = 0x1813_0000 + n;
            let source = SeededSource::new(seed, 2 * GIB);
            upload_request(
                work.node_id,
                &format!("two-gib-{n}.bin"),
                source,
                hashed_seeded(seed, 2 * GIB),
                None,
                new_key(),
            )
        })
        .collect();
    let cancel_at: Mutex<Option<(Instant, std::time::Duration)>> = Mutex::new(None);

    // Act
    let started = Instant::now();
    let one = |request| {
        let api = &api;
        async move {
            let result = api.upload(request, store(), Arc::new(NullProgress)).await;
            (result, Instant::now())
        }
    };
    let canceller = async {
        tokio::time::sleep(Duration::from_secs(5)).await;
        *cancel_at.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Instant::now(), proxy.elapsed()));
        api.cancel();
    };
    let mut requests = requests.into_iter();
    let (a, b, c, ()) = tokio::join!(
        one(requests.next().expect("first")),
        one(requests.next().expect("second")),
        one(requests.next().expect("third")),
        canceller
    );
    let (cancelled, cancelled_on_proxy) = cancel_at
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .expect("cancel ran");
    // A window to see whether anything is still sent after `cancel()`.
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Assert
    let entries = proxy.entries();
    run.case.note_text(proxy.log_text());
    let mut ended_ms = Vec::new();
    for (result, ended) in [a, b, c] {
        if let Err(error) = &result {
            run.case.note_error("upload", error);
        }
        assert_eq!(result, Err(SyncError::Cancelled));
        let after = ended.saturating_duration_since(cancelled);
        ended_ms.push(after.as_millis() as u64);
        assert!(
            after <= Duration::from_secs(1),
            "an upload ended {after:?} after cancel()"
        );
    }
    let blocks_before: usize = entries
        .iter()
        .filter(|entry| entry.method == "PUT" && entry.path.contains("/blocks/"))
        .count();
    let late: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.at > cancelled_on_proxy + Duration::from_millis(50))
        .map(|entry| entry.target.as_str())
        .collect();
    assert!(
        blocks_before >= 3,
        "the uploads were sending blocks when cancelled ({blocks_before} PUTs)"
    );
    assert!(late.is_empty(), "requests sent after cancel(): {late:?}");
    run.case.measure(
        "cancel",
        json!({
            "cancel_after_ms": (cancelled - started).as_millis() as u64,
            "ended_after_cancel_ms": ended_ms,
            "block_puts_before_cancel": blocks_before,
            "requests_after_cancel": late.len(),
        }),
    );
    run.case.pass();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_18_memory_stays_bounded_during_a_5_gib_upload() {
    // Arrange
    let run = begin(
        "IT-13-18",
        "it_13_18_memory_stays_bounded_during_a_5_gib_upload",
    )
    .await;
    let token = run.token("it-13-18-rss").await;
    let api = direct(&run.env, DeviceToken::new(&token)).await;
    let samples: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let baseline = rss_bytes();
    let done = tokio::sync::Notify::new();

    // Act
    let sampler = async {
        loop {
            samples
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(rss_bytes());
            tokio::select! {
                () = done.notified() => return,
                () = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
        }
    };
    let work = async {
        let result = upload_ds09(&run, &api, "it-13-18").await;
        samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(rss_bytes());
        done.notify_one();
        result
    };
    let ((reference, _, took), ()) = tokio::join!(work, sampler);

    // Assert
    let samples = samples.into_inner().unwrap_or_else(PoisonError::into_inner);
    let peak = samples.iter().copied().max().unwrap_or(0);
    run.case.measure(
        "rss",
        json!({
            "baseline_bytes": baseline,
            "peak_bytes": peak,
            "samples": samples.len(),
            "limit_bytes": RSS_LIMIT,
            "upload_ms": took.as_millis() as u64,
            "size": reference.size,
        }),
    );
    assert!(
        samples.len() >= 3,
        "RSS was sampled every second ({} samples)",
        samples.len()
    );
    assert!(
        peak <= RSS_LIMIT,
        "RSS peaked at {peak} bytes, limit {RSS_LIMIT}"
    );
    run.case.pass();
}
