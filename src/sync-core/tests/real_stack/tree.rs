//! IT-13-6 (AC-3 of AZ-3971: base revisions with two clients of one account) and IT-13-14 (AC-6: listings
//! and `lookup_revisions` over 2,500 files).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use sync_core::{
    BatchReport, BatchSink, FileSource, HttpSyncClient, SmallFile, StoreError, SyncApi, SyncError,
};
use sync_core_proto::{BatchEntry, CommitOutcome, FileHash, NodeKind};
use uuid::Uuid;

use crate::stack_support::{
    DeviceToken, Entry, Match, Proxy, SeededSource, hashed_seeded, seeded_bytes, via,
};
use crate::{Run, begin, list_all, new_key, store, upload_request, work_folder};

const COMMIT: Match = Match::Exact("/api/v1/commits");
const START: Match = Match::Exact("/api/v1/uploads");
const LOOKUP: Match = Match::Exact("/api/v1/revisions:lookup");

/// `upload` of a seeded file of `len` bytes (the block path, whatever the size).
async fn put(
    api: &HttpSyncClient,
    parent: Uuid,
    name: &str,
    seed: u64,
    len: u64,
    base: Option<Uuid>,
) -> Result<CommitOutcome, SyncError> {
    let request = upload_request(
        parent,
        name,
        SeededSource::new(seed, len),
        hashed_seeded(seed, len),
        base,
        new_key(),
    );
    api.upload(
        request,
        store(),
        Arc::new(crate::stack_support::NullProgress),
    )
    .await
}

fn published(outcome: Result<CommitOutcome, SyncError>) -> (Uuid, Uuid) {
    match outcome {
        Ok(CommitOutcome::Published {
            node_id,
            revision_id,
        }) => (node_id, revision_id),
        other => panic!("expected Published, got {other:?}"),
    }
}

fn since(proxy: &Proxy, seq: usize) -> Vec<Entry> {
    proxy.entries().into_iter().skip(seq).collect()
}

/// A, B: two devices of the test user, both through the proxy; their work folder `it-13-6` holds `docs/f.txt`
/// at rev1 by A and rev2 by B (base rev1).
struct TwoClients {
    proxy: Proxy,
    a: HttpSyncClient,
    b: HttpSyncClient,
    work: Uuid,
    docs: Uuid,
    file: Uuid,
    rev1: Uuid,
    rev2: Uuid,
}

async fn two_clients(run: &Run) -> TwoClients {
    let token_a = run.token("it-13-6-a").await;
    let token_b = run.token("it-13-6-b").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token_a, "device-a");
    proxy.label(&token_b, "device-b");
    let a = via(&proxy, DeviceToken::new(&token_a)).await;
    let b = via(&proxy, DeviceToken::new(&token_b)).await;
    let work = work_folder(&a, "it-13-6").await.node_id;
    let docs = a.create_folder(work, "docs").await.expect("docs").node_id;
    let (file, rev1) = published(put(&a, docs, "f.txt", 0x0601, 3_000, None).await);
    let (same, rev2) = published(put(&b, docs, "f.txt", 0x0602, 3_100, Some(rev1)).await);
    assert_eq!(
        same, file,
        "B's edit from rev1 is a new revision of the same node"
    );
    TwoClients {
        proxy,
        a,
        b,
        work,
        docs,
        file,
        rev1,
        rev2,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_6_base_revisions_give_typed_outcomes_with_two_clients() {
    // Arrange
    let run = begin(
        "IT-13-6",
        "it_13_6_base_revisions_give_typed_outcomes_with_two_clients",
    )
    .await;
    let t = two_clients(&run).await;

    // Act
    let edit_from = t.proxy.len();
    let edit = put(&t.a, t.docs, "f.txt", 0x0603, 3_200, Some(t.rev1)).await;
    let edit_entries = since(&t.proxy, edit_from);
    let deleted = t.a.delete_node(t.file, Some(t.rev1)).await;
    let archive =
        t.a.create_folder(t.work, "archive")
            .await
            .expect("archive")
            .node_id;
    let move_from = t.proxy.len();
    let moved =
        t.a.move_node(t.docs, archive, "docs")
            .await
            .expect("move of the parent");
    let move_entries = since(&t.proxy, move_from);
    let (theirs, _) = published(put(&t.b, t.docs, "g.txt", 0x0604, 1_000, None).await);
    let collide_from = t.proxy.len();
    let collision = put(&t.a, t.docs, "g.txt", 0x0605, 1_100, None).await;
    let collide_entries = since(&t.proxy, collide_from);
    let (items, _) = list_all(&t.a, t.docs).await;

    // Assert
    run.case.note_text(t.proxy.log_text());
    let names: BTreeMap<Uuid, String> = items
        .iter()
        .map(|item| (item.node_id, item.name.clone()))
        .collect();
    let Ok(CommitOutcome::ConflictCopy {
        node_id: edit_node,
        revision_id: edit_revision,
        copy_node_id: edit_copy,
    }) = edit
    else {
        panic!("an upload from a stale base is ConflictCopy, got {edit:?}");
    };
    assert_eq!(edit_node, t.file, "the conflict names the edited node");
    assert_ne!(edit_copy, t.file, "the copy is a node of its own");
    let current = items.iter().find(|item| item.node_id == t.file);
    assert_eq!(
        current.and_then(|item| item.current_revision),
        Some(edit_revision),
        "the answer names the revision the next edit is based on"
    );
    let stored = t.a.get_revision(edit_revision).await.expect("the revision");
    let sent = SeededSource::new(0x0603, 3_200)
        .identity()
        .expect("identity");
    assert_eq!(stored.client_mtime, Some(sent.client_mtime()));
    let copy_name = names.get(&edit_copy).expect("the copy is listed");
    assert_ne!(copy_name, "f.txt", "the copy carries a server-chosen name");
    let held: BTreeSet<String> = items
        .iter()
        .filter(|item| item.node_id == t.file || item.node_id == edit_copy)
        .filter_map(|item| item.content_hash.map(|hash| hash.to_string()))
        .collect();
    let both: BTreeSet<String> = [0x0602u64, 0x0603]
        .iter()
        .zip([3_100u64, 3_200])
        .map(|(seed, len)| hashed_seeded(*seed, len).file_hash.to_string())
        .collect();
    assert_eq!(
        held, both,
        "the node and its copy hold B's rev2 and A's edit: nothing is lost"
    );
    assert_eq!(
        edit_entries.iter().filter(|e| e.is("POST", COMMIT)).count(),
        1
    );
    match &deleted {
        Err(error @ SyncError::EditedSince { .. }) => run.case.note_error("delete_node", error),
        other => panic!("a delete from a stale base is EditedSince, got {other:?}"),
    }
    let delete = t
        .proxy
        .entries()
        .into_iter()
        .find(|entry| entry.method == "DELETE")
        .expect("the delete went out");
    assert!(
        delete
            .target
            .ends_with(&format!("{}?base_revision={}", t.file, t.rev1)),
        "the delete carries the base revision: {}",
        delete.target
    );
    let patches: Vec<&Entry> = move_entries
        .iter()
        .filter(|e| e.method == "PATCH")
        .collect();
    assert_eq!(patches.len(), 1, "one move request");
    let body = patches[0].request_json();
    assert!(
        body.get("base_revision").is_none(),
        "the move has no base revision: {body}"
    );
    assert_eq!(body["parent_id"], Value::from(archive.to_string()));
    assert!(
        patches[0].path.ends_with(&t.docs.to_string()),
        "the move names the node"
    );
    assert_eq!(
        (moved.node_id, moved.parent_id),
        (t.docs, Some(archive)),
        "the node id is kept"
    );
    let Ok(CommitOutcome::ConflictCopy {
        node_id: collided,
        copy_node_id: collided_copy,
        ..
    }) = collision
    else {
        panic!("a new file at a taken name is ConflictCopy, got {collision:?}");
    };
    assert_ne!(collided, theirs, "the existing g.txt is untouched");
    let collided_name = names
        .get(&collided_copy)
        .expect("the colliding file is listed");
    assert_ne!(
        collided_name, "g.txt",
        "the colliding file got a server-chosen name"
    );
    assert_eq!(
        collide_entries
            .iter()
            .filter(|e| e.is("POST", COMMIT))
            .count(),
        1,
        "exactly 1 commit"
    );
    let start_names: Vec<String> = collide_entries
        .iter()
        .filter(|e| e.is("POST", START))
        .map(|e| {
            e.request_json()["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(
        start_names,
        vec!["g.txt".to_owned()],
        "one start_upload for g.txt, no retry under another name"
    );
    run.case.measure(
        "it_13_6",
        json!({"edit_copy_name": copy_name, "collision_name": collided_name, "delete_error": format!("{deleted:?}")}),
    );
    run.case.pass();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_6_a_stale_delete_names_the_current_revision() {
    // Arrange
    let run = begin(
        "IT-13-6",
        "it_13_6_a_stale_delete_names_the_current_revision",
    )
    .await;
    let t = two_clients(&run).await;

    // Act
    let deleted = t.a.delete_node(t.file, Some(t.rev1)).await;

    // Assert
    run.case.note_text(t.proxy.log_text());
    if let Err(error) = &deleted {
        run.case.note_error("delete_node", error);
    }
    let problem = t
        .proxy
        .entries()
        .into_iter()
        .find(|entry| entry.method == "DELETE")
        .map(|entry| entry.response_json())
        .unwrap_or(Value::Null);
    run.case.measure("edited_since_problem", problem.clone());
    assert_eq!(
        deleted,
        Err(SyncError::EditedSince {
            current: Some(t.rev2)
        }),
        "IT-13-6 expects EditedSince{{current: rev2}}; the server's 409 body was {problem}"
    );
    run.case.pass();
}

/// Results of the batches, by staged key.
#[derive(Default)]
struct Results(std::sync::Mutex<Vec<BatchReport>>);

impl BatchSink for Results {
    fn on_batch(&self, report: BatchReport) -> Result<(), StoreError> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(report);
        Ok(())
    }
}

/// DS-01's sizes: log-uniform from 1 KiB to 1 MiB, seeded per file.
fn ds01_size(seed: u64) -> u64 {
    let word = u64::from_le_bytes(
        seeded_bytes(seed ^ 0xD501, 8)
            .try_into()
            .expect("eight bytes"),
    );
    let unit = (word >> 11) as f64 / (1u64 << 53) as f64;
    (1024.0 * 1024f64.powf(unit)).floor() as u64
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the e2e stack; run with tests/tools/sync-core-suite.sh"]
async fn it_13_14_listings_carry_hashes_and_lookups_go_in_chunks_of_1000() {
    // Arrange
    let run = begin(
        "IT-13-14",
        "it_13_14_listings_carry_hashes_and_lookups_go_in_chunks_of_1000",
    )
    .await;
    let token = run.token("it-13-14").await;
    let proxy = Proxy::start(&run.env).await;
    proxy.log_to(
        run.case
            .dir()
            .join(format!("{}-proxy.jsonl", run.case.name)),
    );
    proxy.label(&token, "device");
    let api = via(&proxy, DeviceToken::new(&token)).await;
    let work = work_folder(&api, "it-13-14").await.node_id;
    let folders: BTreeSet<Uuid> = subfolders(&api, work).await;
    let mut local: BTreeMap<String, (FileHash, Value)> = BTreeMap::new();
    let files: Vec<SmallFile> = (0..2_500u64)
        .map(|n| {
            let seed = 0x1400_0000 + n;
            let size = ds01_size(seed);
            let name = format!("ds01-{n:04}.bin");
            let meta = json!({"ds": "DS-01", "n": n});
            let hash = hashed_seeded(seed, size).file_hash;
            local.insert(name.clone(), (hash, meta.clone()));
            SmallFile {
                entry: BatchEntry {
                    staged_key: new_key(),
                    parent: work,
                    name,
                    base_revision: None,
                    file_hash: hash,
                    client_mtime: None,
                    client_meta: Some(meta),
                    import_hint: None,
                },
                source: SeededSource::new(seed, size),
            }
        })
        .collect();
    let bytes: u64 = files
        .iter()
        .map(|file| file.source.len().unwrap_or(0))
        .sum();
    let uploaded = Instant::now();
    let skipped = api
        .upload_small(files, store(), Arc::new(Results::default()))
        .await
        .expect("2,500 small files");
    assert!(skipped.is_empty(), "no file skipped: {skipped:?}");
    let upload_took = uploaded.elapsed();
    let unknown: Vec<FileHash> = (0..10u64)
        .map(|n| hashed_seeded(0x14FF_0000 + n, 100).file_hash)
        .collect();
    let mut hashes: Vec<FileHash> = local.values().map(|(hash, _)| *hash).collect();
    hashes.extend(unknown);

    // Act
    let listed = Instant::now();
    let (items, pages) = list_all(&api, work).await;
    let list_took = listed.elapsed();
    let lookup_from = proxy.len();
    let looked = Instant::now();
    let found = api.lookup_revisions(&hashes).await;
    let lookup_took = looked.elapsed();

    // Assert
    let lookups: Vec<usize> = since(&proxy, lookup_from)
        .iter()
        .filter(|entry| entry.is("POST", LOOKUP))
        .map(|entry| {
            entry.request_json()["content_hashes"]
                .as_array()
                .map_or(0, Vec::len)
        })
        .collect();
    run.case.note_text(proxy.log_text());
    let file_items: Vec<_> = items
        .iter()
        .filter(|item| item.kind == NodeKind::File)
        .collect();
    let folder_items: Vec<_> = items
        .iter()
        .filter(|item| item.kind == NodeKind::Folder)
        .collect();
    assert_eq!(file_items.len(), 2_500);
    for item in &file_items {
        let (hash, _) = local.get(&item.name).expect("a listed file is one of ours");
        assert_eq!(
            item.content_hash.as_ref(),
            Some(hash),
            "{} carries its BLAKE3",
            item.name
        );
    }
    assert_eq!(
        folder_items
            .iter()
            .map(|item| item.node_id)
            .collect::<BTreeSet<_>>(),
        folders
    );
    assert!(
        folder_items.iter().all(|item| item.content_hash.is_none()),
        "folders carry no hash"
    );
    run.case.measure(
        "it_13_14",
        json!({
            "files": file_items.len(),
            "bytes": bytes,
            "pages": pages,
            "upload_ms": upload_took.as_millis() as u64,
            "list_ms": list_took.as_millis() as u64,
            "lookup_ms": lookup_took.as_millis() as u64,
            "lookup_calls": lookups,
            "lookup_result": found.as_ref().map(Vec::len).map_err(ToString::to_string),
        }),
    );
    let found = found.unwrap_or_else(|error| {
        panic!(
            "lookup_revisions of 2,510 hashes: {error}. The server's lookup items are {{revision_id, node_id, \
             content_hash, client_meta}} (api_v1_surface.md, Revisions), which is the client's RevisionRef \
             (D11); the case log has the DTO or membership warning. Calls sent: {lookups:?}"
        )
    });
    assert_eq!(
        lookups,
        vec![1000, 1000, 510],
        "3 lookup calls of 1000, 1000 and 510 hashes"
    );
    assert_eq!(found.len(), 2_500, "unknown hashes add nothing");
    let by_hash: BTreeMap<String, &Value> = local
        .values()
        .map(|(hash, meta)| (hash.to_string(), meta))
        .collect();
    for revision in &found {
        let meta = by_hash
            .get(&revision.content_hash.to_string())
            .expect("a found revision is one of ours");
        assert_eq!(
            revision.client_meta.as_ref(),
            Some(*meta),
            "client_meta comes back"
        );
    }
    run.case.pass();
}

/// Three subfolders next to the files, so the listing holds folders too.
async fn subfolders(api: &HttpSyncClient, work: Uuid) -> BTreeSet<Uuid> {
    let mut made = BTreeSet::new();
    for name in ["sub-a", "sub-b", "sub-c"] {
        made.insert(
            api.create_folder(work, name)
                .await
                .expect("subfolder")
                .node_id,
        );
    }
    made
}
