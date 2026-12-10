//! IT-13-7 (AC-4 of AZ-3971): the batch record is saved before the first staging, and kills after
//! `save_batch`, after 150 stagings and after `batch_commit` was sent each send the saved batch again unchanged,
//! and the host uploads what the server lost, until it holds 300 files with no duplicate. A kill is the client dropped with everything in memory; the
//! checkpoint store and the host's results survive it, as a host's database does.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::json;
use sync_core::{
    BatchOutcome, CheckpointStore, MemoryCheckpointStore, SmallFile, takes_staged_path,
};
use sync_core_proto::{BatchEntry, CommitOutcome, EntryResult, NodeKind};
use uuid::Uuid;

use crate::batch_host::{
    BATCH, Event, Gate, STAGED, Sink, SpyStore, Timeline, batch_ids, restart, staged_ok,
};
use crate::stack_support::{
    BLOCK, DeviceToken, Match, NullProgress, Proxy, Rule, SeededSource, eventually, hashed_seeded,
    via,
};
use crate::{begin, list_all, new_key, store, upload_request, work_folder};

const KILL_WAIT: Duration = Duration::from_secs(120);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_7_killed_batches_replay_to_300_files_without_duplicates() {
    // Arrange
    let run = begin(
        "IT-13-7",
        "it_13_7_killed_batches_replay_to_300_files_without_duplicates",
    )
    .await;
    let token = run.token("it-13-7").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let credentials = DeviceToken::new(&token);
    let host = via(&proxy, credentials.clone()).await;
    let work = work_folder(&host, "it-13-7").await.node_id;
    let rows_before = run.ctl.table_rows().await;
    let mut sizes: Vec<(String, u64)> = (0..297u64)
        .map(|n| (format!("small-{n:03}.bin"), 1024 + (n * 7919) % (63 * 1024)))
        .collect();
    sizes.push(("ds23-2mib-minus-1.bin".to_owned(), BLOCK - 1));
    sizes.push(("ds23-2mib.bin".to_owned(), BLOCK));
    let big = ("ds23-2mib-plus-1.bin".to_owned(), BLOCK + 1);
    let mut local: BTreeMap<String, String> = BTreeMap::new();
    let files: Vec<SmallFile> = sizes
        .iter()
        .enumerate()
        .map(|(n, (name, size))| {
            let seed = 0x0700_0000 + n as u64;
            let hash = hashed_seeded(seed, *size).file_hash;
            local.insert(name.clone(), hash.to_string());
            SmallFile {
                entry: BatchEntry {
                    staged_key: new_key(),
                    parent: work,
                    name: name.clone(),
                    base_revision: None,
                    file_hash: hash,
                    client_mtime: None,
                    client_meta: None,
                    import_hint: None,
                },
                source: SeededSource::new(seed, *size),
            }
        })
        .collect();
    assert!(
        files
            .iter()
            .all(|file| takes_staged_path(file.source.len().unwrap_or(u64::MAX)))
    );
    assert!(!takes_staged_path(big.1), "2 MiB + 1 takes the block path");
    let big_hashed = hashed_seeded(0x07FF_0000, big.1);
    local.insert(big.0.clone(), big_hashed.file_hash.to_string());
    let big_outcome = host
        .upload(
            upload_request(
                work,
                &big.0,
                SeededSource::new(0x07FF_0000, big.1),
                big_hashed,
                None,
                new_key(),
            ),
            store(),
            Arc::new(NullProgress),
        )
        .await;
    assert!(
        matches!(big_outcome, Ok(CommitOutcome::Published { .. })),
        "{big_outcome:?}"
    );
    let timeline = Arc::new(Timeline::default());
    let spy = Arc::new(SpyStore {
        inner: MemoryCheckpointStore::new(),
        timeline: timeline.clone(),
        gate: Mutex::new(None),
    });
    let sink = Arc::new(Sink {
        timeline: timeline.clone(),
        reports: Mutex::new(Vec::new()),
    });

    // Act 1: killed right after the first save_batch.
    let (gate, release) = Gate::new();
    *spy.gate.lock().unwrap_or_else(PoisonError::into_inner) = Some(gate.clone());
    let client = via(&proxy, credentials.clone()).await;
    tokio::select! {
        result = client.upload_small(files.clone(), spy.clone(), sink.clone()) => {
            panic!("the first run ended before its kill: {result:?}")
        }
        () = gate.reached.notified() => {}
    }
    drop(client);
    release.send(()).expect("the gate waits for its release");
    let staged_after_save = staged_ok(&proxy);
    let saved = spy.load_batches().expect("memory store reads");

    // Act 2: killed after 150 stagings.
    proxy.arm(Rule::RefuseAfter {
        method: "PUT",
        path: STAGED,
        after: 150,
    });
    let client = via(&proxy, credentials.clone()).await;
    tokio::select! {
        result = restart(&client, &spy, &sink, &files) => panic!("the second run ended before its kill: {result:?}"),
        () = eventually(KILL_WAIT, "150 stagings", || staged_ok(&proxy) >= 150) => {}
    }
    drop(client);
    proxy.disarm();
    let staged_at_kill = staged_ok(&proxy);

    // Act 3: killed after batch_commit was sent (the server applied it; its answer never arrives).
    proxy.arm(Rule::DropAnswer {
        method: "POST",
        path: BATCH,
        times: u32::MAX,
    });
    let client = via(&proxy, credentials.clone()).await;
    let answer_dropped = || {
        proxy
            .entries()
            .iter()
            .any(|entry| entry.is("POST", BATCH) && entry.fault == Some("answer dropped"))
    };
    tokio::select! {
        result = restart(&client, &spy, &sink, &files) => panic!("the third run ended before its kill: {result:?}"),
        () = eventually(KILL_WAIT, "a batch commit sent", answer_dropped) => {}
    }
    drop(client);
    proxy.disarm();

    // Act 4: the last restart finishes.
    let client = via(&proxy, credentials.clone()).await;
    let skipped = restart(&client, &spy, &sink, &files)
        .await
        .expect("the replay finishes");
    let (items, _) = list_all(&client, work).await;
    let rows_after = run.ctl.table_rows().await;

    // Assert
    let entries = proxy.entries();
    run.case.note_text(proxy.log_text());
    assert!(skipped.is_empty(), "no file skipped: {skipped:?}");
    assert_eq!(
        staged_after_save, 0,
        "the kill after save_batch came before any staging"
    );
    assert!(
        !saved.is_empty(),
        "the batch record survived the first kill"
    );
    assert!(staged_at_kill >= 150);
    let first_id = saved[0].commit_id;
    let first_keys: BTreeSet<Uuid> = saved[0]
        .entries
        .iter()
        .map(|entry| entry.staged_key)
        .collect();
    let events = timeline.events();
    let saved_at = events
        .iter()
        .find(|(_, event)| *event == Event::Save(first_id))
        .map(|(at, _)| *at)
        .expect("the save is on the timeline");
    let first_staging = entries
        .iter()
        .filter(|entry| entry.is("PUT", STAGED))
        .filter(|entry| {
            entry
                .path
                .rsplit('/')
                .next()
                .and_then(|key| key.parse::<Uuid>().ok())
                .is_some_and(|key| first_keys.contains(&key))
        })
        .map(|entry| proxy.instant_of(entry))
        .min()
        .expect("the batch was staged");
    assert!(
        saved_at < first_staging,
        "save_batch precedes every stage_small of its batch"
    );
    let ids = batch_ids(&entries);
    let dropped = entries
        .iter()
        .find(|entry| entry.is("POST", BATCH) && entry.fault == Some("answer dropped"))
        .expect("the dropped answer was logged");
    let (dropped_request, dropped_answer) = (dropped.request_json(), dropped.response_json());
    let replayed_hex = dropped_request["commit_id"]
        .as_str()
        .expect("a commit carries its id");
    assert!(
        ids.iter().filter(|id| *id == replayed_hex).count() >= 2,
        "the commit id was replayed: {ids:?}"
    );
    let replayed = entries
        .iter()
        .rev()
        .find(|entry| {
            entry.is("POST", BATCH)
                && entry.fault.is_none()
                && entry.request_json()["commit_id"] == replayed_hex
        })
        .expect("the replay was answered");
    assert_eq!(
        replayed.request_json(),
        dropped_request,
        "the saved batch is sent unchanged"
    );
    let replayed_answer = replayed.response_json();
    let stored = dropped_answer["entries"]
        .as_array()
        .filter(|entries| !entries.is_empty())
        .expect("the dropped answer holds the batch's results");
    assert_eq!(
        Some(stored.len()),
        dropped_request["entries"].as_array().map(Vec::len),
        "one result per entry"
    );
    assert_eq!(
        replayed_answer["entries"], dropped_answer["entries"],
        "the server returns the stored response"
    );
    assert!(
        events
            .iter()
            .any(|(_, event)| *event == Event::Clear(first_id)),
        "the replayed batch's record was cleared"
    );
    assert!(
        spy.load_batches().expect("memory store reads").is_empty(),
        "no batch record is left"
    );
    for (at, event) in &events {
        if let Event::Clear(id) = event {
            assert!(
                events
                    .iter()
                    .any(|(t, e)| *e == Event::Report(*id) && t <= at),
                "clear_batch runs after the results are stored"
            );
        }
    }
    let reports = sink
        .reports
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    for report in &reports {
        let BatchOutcome::Committed(result) = &report.outcome else {
            panic!(
                "a replayed batch is answered, not refused: {:?}",
                report.outcome
            );
        };
        assert!(result.entries.iter().all(|entry| match entry {
            EntryResult::Committed { .. } => true,
            EntryResult::EntryError { code } => code == "upload_session_gone",
        }));
    }
    let names: Vec<&str> = items
        .iter()
        .filter(|item| item.kind == NodeKind::File)
        .map(|item| item.name.as_str())
        .collect();
    let unique: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(names.len(), 300, "300 files on the server");
    assert_eq!(unique.len(), 300, "0 duplicates");
    for item in &items {
        assert_eq!(
            item.content_hash.map(|hash| hash.to_string()).as_ref(),
            local.get(&item.name)
        );
    }
    let revisions = rows_after["revisions"].as_u64().unwrap_or(0)
        - rows_before["revisions"].as_u64().unwrap_or(0);
    let nodes =
        rows_after["nodes"].as_u64().unwrap_or(0) - rows_before["nodes"].as_u64().unwrap_or(0);
    assert_eq!(
        (revisions, nodes),
        (300, 300),
        "one node and one revision per file"
    );
    let batch_names: BTreeSet<String> = entries
        .iter()
        .filter(|entry| entry.is("POST", BATCH))
        .flat_map(|entry| {
            entry.request_json()["entries"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|e| e["name"].as_str().unwrap_or_default().to_owned())
        })
        .collect();
    let started_names: Vec<String> = entries
        .iter()
        .filter(|entry| entry.is("POST", Match::Exact("/api/v1/uploads")))
        .map(|entry| {
            entry.request_json()["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert!(
        !batch_names.contains(&big.0),
        "2 MiB + 1 never goes through a batch"
    );
    assert!(
        batch_names.contains("ds23-2mib.bin"),
        "2 MiB goes through a batch"
    );
    assert_eq!(
        started_names,
        vec![big.0.clone()],
        "2 MiB + 1 took the block path"
    );
    run.case.measure(
        "it_13_7",
        json!({
            "commit_id_sends": ids.iter().filter(|id| *id == replayed_hex).count(),
            "staged_puts": entries.iter().filter(|e| e.is("PUT", STAGED)).count(),
            "staged_at_second_kill": staged_at_kill,
            "batches_reported": reports.len(),
            "revisions_added": revisions,
        }),
    );
    run.case.pass();
}
