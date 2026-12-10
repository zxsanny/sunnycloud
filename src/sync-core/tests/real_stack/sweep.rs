//! ST-13-2 (AC-10 of AZ-3971): no operation bypasses the shared request path. Every operation runs on the real
//! stack with the sentinel tokens (`ACC-SENTINEL` as the bearer, `REF-SENTINEL` as a session's refresh
//! token): each one sends the access sentinel in `Authorization` only and ends `Unauthorized`; each one ends
//! `Cancelled` with nothing sent after `cancel()`. Then the DEBUG logs, error texts and request URLs of this
//! case and of every case of the run are searched for the sentinels: 0 occurrences.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use serde_json::{Value, json};
use sync_core::{
    BatchRecord, BatchReport, BatchSink, CheckpointStore, CredentialProvider, FileSource,
    HashCheckpoint, HttpSyncClient, SmallFile, StoreError, SyncApi, SyncError,
};
use sync_core_proto::{BatchCommit, BatchEntry, CommitOutcome, Cursor, RevisionRef};
use uuid::Uuid;

use crate::stack_support::{
    ACCESS_SENTINEL, DeviceToken, Entry, NullProgress, Proxy, REFRESH_SENTINEL, SeededSource,
    SentinelToken, eventually, hashed_seeded, seeded_bytes, via,
};
use crate::{CountingSink, begin, new_key, store, upload_request, work_folder};

/// Every operation of `SyncApi` and the inherent upload calls; the last three are sent without a credential.
const OPERATIONS: [&str; 21] = [
    "root_node",
    "list_children",
    "get_revision",
    "lookup_revisions",
    "create_folder",
    "move_node",
    "delete_node",
    "stage_small",
    "batch_commit",
    "download",
    "poll_changes",
    "head_cursor",
    "upload",
    "upload_small",
    "resume_batches",
    "refresh",
    "sign_out",
    "hash_file",
    "device_grant_request",
    "device_grant_poll",
    "exchange_mobile_code",
];
const ANONYMOUS: [&str; 3] = [
    "device_grant_request",
    "device_grant_poll",
    "exchange_mobile_code",
];
const SMALL: u64 = 4096;

struct Quiet;

impl BatchSink for Quiet {
    fn on_batch(&self, _report: BatchReport) -> Result<(), StoreError> {
        Ok(())
    }
}

/// What the operations act on: a folder, a file and its revision, a cursor.
struct Targets {
    folder: Uuid,
    file: Uuid,
    revision: RevisionRef,
    cursor: Cursor,
}

fn small_file(parent: Uuid, seed: u64) -> SmallFile {
    SmallFile {
        entry: BatchEntry {
            staged_key: new_key(),
            parent,
            name: format!("sweep-{seed:x}.bin"),
            base_revision: None,
            file_hash: hashed_seeded(seed, SMALL).file_hash,
            client_mtime: None,
            client_meta: None,
            import_hint: None,
        },
        source: SeededSource::new(seed, SMALL),
    }
}

async fn operation(api: &HttpSyncClient, name: &str, t: &Targets) -> Result<(), SyncError> {
    let seed = u64::from(rand_tail());
    match name {
        "root_node" => api.root_node().await.map(|_| ()),
        "list_children" => api.list_children(t.folder, None).await.map(|_| ()),
        "get_revision" => api.get_revision(t.revision.revision_id).await.map(|_| ()),
        "lookup_revisions" => api
            .lookup_revisions(&[t.revision.content_hash])
            .await
            .map(|_| ()),
        "create_folder" => api
            .create_folder(t.folder, &format!("sweep-{seed:x}"))
            .await
            .map(|_| ()),
        "move_node" => api
            .move_node(t.file, t.folder, "sweep-moved.bin")
            .await
            .map(|_| ()),
        "delete_node" => api.delete_node(t.file, Some(t.revision.revision_id)).await,
        "stage_small" => {
            let bytes = seeded_bytes(seed, 100);
            let hash = sc_ids::hash_block(&bytes);
            api.stage_small(new_key(), Bytes::from(bytes), hash)
                .await
                .map(|_| ())
        }
        "batch_commit" => {
            let file = small_file(t.folder, seed);
            api.batch_commit(BatchCommit {
                commit_id: new_key(),
                entries: vec![file.entry],
            })
            .await
            .map(|_| ())
        }
        "download" => api
            .download(&t.revision, CountingSink::new(), 0)
            .await
            .map(|_| ()),
        "poll_changes" => api
            .poll_changes(t.cursor, Duration::from_secs(1), None)
            .await
            .map(|_| ()),
        "head_cursor" => api.head_cursor().await.map(|_| ()),
        "upload" => {
            let request = upload_request(
                t.folder,
                &format!("sweep-upload-{seed:x}.bin"),
                SeededSource::new(seed, SMALL),
                hashed_seeded(seed, SMALL),
                None,
                new_key(),
            );
            api.upload(request, store(), Arc::new(NullProgress))
                .await
                .map(|_| ())
        }
        "upload_small" => api
            .upload_small(vec![small_file(t.folder, seed)], store(), Arc::new(Quiet))
            .await
            .map(|_| ())
            .map_err(batch_error),
        "resume_batches" => {
            let file = small_file(t.folder, seed);
            let held = store();
            held.save_batch(BatchRecord {
                commit_id: new_key(),
                entries: vec![file.entry.clone()],
            })
            .expect("memory store saves");
            let source = Arc::clone(&file.source);
            let resolve =
                move |_: &BatchEntry| -> Option<Arc<dyn FileSource>> { Some(Arc::clone(&source)) };
            api.resume_batches(held, Arc::new(Quiet), &resolve)
                .await
                .map(|_| ())
                .map_err(batch_error)
        }
        "refresh" => api.refresh().await,
        "sign_out" => api.sign_out().await,
        "hash_file" => {
            let checkpoint = HashCheckpoint {
                store: store(),
                local_key: "sweep".to_owned(),
                commit_id: new_key(),
            };
            api.hash_file(
                SeededSource::new(seed, SMALL),
                None,
                Arc::new(NullProgress),
                checkpoint,
            )
            .await
            .map(|_| ())
        }
        "device_grant_request" => api.device_grant_request("sweep", "linux").await.map(|_| ()),
        "device_grant_poll" => api.device_grant_poll("not-a-device-code").await.map(|_| ()),
        "exchange_mobile_code" => api
            .exchange_mobile_code(
                "not-a-code",
                "not-a-verifier-but-long-enough-0123456789abcdef",
            )
            .await
            .map(|_| ()),
        other => panic!("unknown operation {other}"),
    }
}

fn batch_error(error: sync_core::BatchRunError) -> SyncError {
    match error {
        sync_core::BatchRunError::Sync(error) => error,
        sync_core::BatchRunError::Store(_) => SyncError::Io {
            kind: std::io::ErrorKind::Other,
        },
    }
}

fn rand_tail() -> u32 {
    new_key().as_u128() as u32
}

fn since(proxy: &Proxy, from: usize) -> Vec<Entry> {
    proxy.entries().into_iter().skip(from).collect()
}

/// Counts the sentinels in every file the run wrote to the suite folder (other cases' logs, proxy logs,
/// report rows) and reads each case's own token count.
fn whole_run(dir: &std::path::Path) -> (BTreeMap<String, usize>, Vec<Value>) {
    let mut found = BTreeMap::new();
    let mut counts = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the suite folder") {
        let path = entry.expect("a suite folder entry").path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = File::open(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut hits = 0;
        for line in BufReader::new(file).split(b'\n') {
            let line = line.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let text = String::from_utf8_lossy(&line);
            hits += text.matches(ACCESS_SENTINEL).count() + text.matches(REFRESH_SENTINEL).count();
            if name == "measurements.jsonl" {
                let row: Value = serde_json::from_str(&text).expect("a measurement row is JSON");
                if row["name"] == "token_occurrences" {
                    counts.push(row);
                }
            }
        }
        found.insert(name, hits);
    }
    (found, counts)
}

/// The test names of the rows in the run's `report.csv` (names hold no comma).
fn cases_in_report(dir: &std::path::Path) -> Vec<String> {
    let path = dir.join("report.csv");
    if !path.exists() {
        return Vec::new();
    }
    let report = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    report
        .lines()
        .skip(1)
        .filter_map(|line| line.split(',').nth(1).map(str::to_owned))
        .filter(|name| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn st_13_2_every_operation_takes_the_request_path_and_no_token_leaks() {
    // Arrange
    let run = begin(
        "ST-13-2",
        "st_13_2_every_operation_takes_the_request_path_and_no_token_leaks",
    )
    .await;
    let token = run.token("st-13-2").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let real: Arc<dyn CredentialProvider> = DeviceToken::new(&token);
    let api = via(&proxy, real.clone()).await;
    let folder = work_folder(&api, "st-13-2").await.node_id;
    let hashed = hashed_seeded(0x5132, SMALL);
    let Ok(CommitOutcome::Published {
        node_id: file,
        revision_id,
    }) = api
        .upload(
            upload_request(
                folder,
                "target.bin",
                SeededSource::new(0x5132, SMALL),
                hashed.clone(),
                None,
                new_key(),
            ),
            store(),
            Arc::new(NullProgress),
        )
        .await
    else {
        panic!("the target file is published");
    };
    let targets = Targets {
        folder,
        file,
        revision: RevisionRef {
            revision_id,
            node_id: file,
            content_hash: hashed.file_hash,
            client_meta: None,
        },
        cursor: api.head_cursor().await.expect("head"),
    };
    let mut sentinel_pass = Vec::new();
    let mut cancel_pass = Vec::new();

    // Act 1: the sentinel tokens over every operation, one client each (a refused token stops a client's work).
    for name in OPERATIONS {
        let client = via(&proxy, SentinelToken::session()).await;
        let from = proxy.len();
        let result = operation(&client, name, &targets).await;
        let sent = since(&proxy, from);
        if let Err(error) = &result {
            run.case.note_error(name, error);
        }
        sentinel_pass.push((name, result, sent));
    }

    // Act 2: cancel() first, then every operation; and one long poll cancelled in flight.
    for name in OPERATIONS {
        let client = via(&proxy, real.clone()).await;
        client.cancel();
        let from = proxy.len();
        let result = operation(&client, name, &targets).await;
        if let Err(error) = &result {
            run.case.note_error(name, error);
        }
        cancel_pass.push((name, result, proxy.len() - from));
    }
    let poller = via(&proxy, real.clone()).await;
    let from = proxy.len();
    let mut cancelled_at = None;
    let poll = poller.poll_changes(targets.cursor, Duration::from_secs(30), None);
    let canceller = async {
        eventually(Duration::from_secs(10), "the poll is held", || {
            since(&proxy, from)
                .iter()
                .any(|entry| entry.path == "/api/v1/changes")
        })
        .await;
        cancelled_at = Some(Instant::now());
        poller.cancel();
    };
    let (held, ()) = tokio::join!(poll, canceller);
    let held_ended = Instant::now();
    let after_cancel = proxy.len();
    // A window to see whether the cancelled client still sends anything.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let late = proxy.len() - after_cancel;

    // Act 3: every operation once more with the real token, for the error texts of a working session.
    for name in OPERATIONS {
        let client = via(&proxy, real.clone()).await;
        if let Err(error) = operation(&client, name, &targets).await {
            run.case.note_error(name, &error);
        }
    }

    // Assert
    run.case.note_text(proxy.log_text());
    let mut summary = Vec::new();
    for (name, result, sent) in &sentinel_pass {
        let labels: Vec<&str> = sent.iter().map(|entry| entry.auth.as_str()).collect();
        summary.push(json!({"op": name, "result": format!("{result:?}"), "auth": labels}));
        if *name == "hash_file" {
            assert!(
                sent.is_empty() && result.is_ok(),
                "hash_file is local: {result:?}"
            );
            continue;
        }
        assert!(!sent.is_empty(), "{name} sent nothing");
        assert!(
            labels
                .iter()
                .all(|label| *label == "sentinel-access" || *label == "none"),
            "{name}: only the access sentinel goes in Authorization: {labels:?}"
        );
        if ANONYMOUS.contains(name) {
            assert!(
                labels.iter().all(|label| *label == "none"),
                "{name} is sent without a credential"
            );
            continue;
        }
        assert_eq!(
            result,
            &Err(SyncError::Unauthorized),
            "{name} with a refused session"
        );
        let refreshes: Vec<&Entry> = sent
            .iter()
            .filter(|entry| entry.path == "/api/v1/auth/refresh-tokens")
            .collect();
        assert!(
            !refreshes.is_empty(),
            "{name}: the refused session was refreshed with its refresh token"
        );
        assert!(
            refreshes.iter().all(|entry| {
                entry.auth == "none"
                    && entry
                        .request_json()
                        .to_string()
                        .contains("<sentinel-refresh>")
            }),
            "{name}: the refresh sentinel goes in the refresh body only"
        );
        if *name != "refresh" {
            assert!(
                sent.iter()
                    .any(|entry| entry.auth == "sentinel-access" && entry.status == Some(401)),
                "{name} carried the session's bearer and got 401"
            );
        }
    }
    for (name, result, sent) in &cancel_pass {
        assert_eq!(result, &Err(SyncError::Cancelled), "{name} after cancel()");
        assert_eq!(*sent, 0, "{name} sent {sent} requests after cancel()");
    }
    let cancelled_at = cancelled_at.expect("the poll was cancelled");
    assert_eq!(held, Err(SyncError::Cancelled));
    assert!(
        held_ended - cancelled_at <= Duration::from_secs(1),
        "the held poll ended within 1 s"
    );
    assert_eq!(late, 0, "nothing is sent after the held poll was cancelled");
    let (files, counts) = whole_run(run.case.dir());
    let hits: usize = files.values().sum();
    let scanned: BTreeSet<String> = counts
        .iter()
        .filter_map(|row| row["test"].as_str().map(str::to_owned))
        .collect();
    let unscanned: Vec<String> = cases_in_report(run.case.dir())
        .into_iter()
        .filter(|case| case != run.case.name && !scanned.contains(case))
        .collect();
    run.case.measure("st_13_2_operations", Value::from(summary));
    run.case.measure("st_13_2_run_files", json!(files));
    run.case
        .measure("st_13_2_case_token_counts", Value::from(counts.clone()));
    assert_eq!(
        hits, 0,
        "sentinel occurrences in the run's files: {files:?}"
    );
    assert!(
        unscanned.is_empty(),
        "cases of the run without a token scan: {unscanned:?}"
    );
    assert!(
        counts.iter().all(|row| row["value"] == 0),
        "a case found its own token in its log, errors or URLs: {counts:?}"
    );
    run.case.pass();
}
