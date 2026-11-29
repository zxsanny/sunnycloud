//! AC-2 of AZ-3960: `lookup_revisions` splits any input into requests of at most 1,000 hashes and merges the answers.
//! The fake answers the server's documented lookup items (no `size`, decision D11), and an answer that names a
//! hash its request did not hold, or repeats a revision, is refused (backlog `sync-lookup-answer-membership-check`).

mod connect_support;
mod request_support;
mod support;
mod tree_support;

use serde_json::{Value, json};
use support::{Answer, Route, Script};
use sync_core::{SyncApi, SyncError};
use sync_core_proto::{FileHash, LOOKUP_CHUNK, RevisionRef};
use tree_support::{body_json, connected, file_hash, id, lookup_item, revision_ref, seen};

/// Hashes `1..=count`; those above `known` are unknown to the server.
fn hashes(count: u64) -> Vec<FileHash> {
    (1..=count).map(file_hash).collect()
}

/// One answer per chunk of `LOOKUP_CHUNK`, each holding the server's items for the chunk's known hashes.
fn lookup_script(count: u64, known: u64) -> Script {
    let mut script = Script::new();
    let all: Vec<u64> = (1..=count).collect();
    for chunk in all.chunks(LOOKUP_CHUNK) {
        let items: Vec<Value> = chunk
            .iter()
            .filter(|n| **n <= known)
            .map(|n| lookup_item(*n))
            .collect();
        script = script.on(Route::LookupRevisions, Answer::json(200, &items));
    }
    script
}

fn request_sizes(fixture: &support::Fixture) -> Vec<usize> {
    seen(fixture, Route::LookupRevisions)
        .iter()
        .map(|request| {
            body_json(request)["content_hashes"]
                .as_array()
                .expect("a hash list")
                .len()
        })
        .collect()
}

#[tokio::test]
async fn lookup_of_2510_hashes_sends_1000_1000_and_510_and_merges_2500_refs() {
    // Arrange
    let input = hashes(2510);
    let (api, fixture) = connected(lookup_script(2510, 2500)).await;

    // Act
    let found = api
        .lookup_revisions(&input)
        .await
        .expect("scripted answers");

    // Assert
    assert_eq!(request_sizes(&fixture), vec![1000, 1000, 510]);
    let expected: Vec<RevisionRef> = (1..=2500).map(revision_ref).collect();
    assert_eq!(found, expected);
    assert!(found.iter().all(|found| found.client_meta.is_some()));
}

#[tokio::test]
async fn lookup_chunks_cover_0_1_1000_1001_and_2510_hashes_without_exceeding_1000() {
    for (count, sizes) in [
        (0u64, vec![]),
        (1, vec![1]),
        (1000, vec![1000]),
        (1001, vec![1000, 1]),
        (2510, vec![1000, 1000, 510]),
    ] {
        // Arrange
        let input = hashes(count);
        let (api, fixture) = connected(lookup_script(count, count)).await;

        // Act
        let found = api
            .lookup_revisions(&input)
            .await
            .expect("scripted answers");

        // Assert
        assert_eq!(request_sizes(&fixture), sizes, "{count} hashes");
        assert_eq!(
            found.len(),
            usize::try_from(count).expect("small"),
            "{count} hashes"
        );
    }
}

#[tokio::test]
async fn lookup_sends_the_hashes_as_hex_in_input_order_and_returns_nothing_for_unknown_ones() {
    // Arrange
    let input = hashes(3);
    let (api, fixture) = connected(lookup_script(3, 0)).await;

    // Act
    let found = api
        .lookup_revisions(&input)
        .await
        .expect("scripted answers");

    // Assert
    assert!(found.is_empty());
    let requests = seen(&fixture, Route::LookupRevisions);
    assert_eq!(requests.len(), 1);
    let sent: Vec<String> = body_json(&requests[0])["content_hashes"]
        .as_array()
        .expect("a hash list")
        .iter()
        .map(|hash| hash.as_str().expect("hex text").to_owned())
        .collect();
    let expected: Vec<String> = input.iter().map(ToString::to_string).collect();
    assert_eq!(sent, expected);
}

#[tokio::test]
async fn a_failing_chunk_ends_the_lookup_with_its_error_and_sends_no_further_chunk() {
    // Arrange
    let script = Script::new()
        .on(Route::LookupRevisions, Answer::json(200, &json!([])))
        .on(
            Route::LookupRevisions,
            Answer::problem(sc_error::ErrorCode::BatchTooLarge),
        );
    let (api, fixture) = connected(script).await;

    // Act
    let result = api.lookup_revisions(&hashes(2510)).await;

    // Assert
    assert_eq!(result, Err(SyncError::BatchTooLarge));
    assert_eq!(request_sizes(&fixture), vec![1000, 1000]);
}

#[tokio::test]
async fn an_answer_naming_a_hash_of_another_chunk_is_a_protocol_violation() {
    // Arrange: the second chunk (hashes 1001..=1001) is answered with the item of hash 1, which only the first
    // chunk asked about.
    let script = Script::new()
        .on(Route::LookupRevisions, Answer::json(200, &json!([])))
        .on(
            Route::LookupRevisions,
            Answer::json(200, &json!([lookup_item(1)])),
        );
    let (api, fixture) = connected(script).await;

    // Act
    let result = api.lookup_revisions(&hashes(1001)).await;

    // Assert
    assert_eq!(
        result,
        Err(SyncError::ProtocolViolation {
            detail: "lookup answer names a hash that was not asked"
        })
    );
    assert_eq!(request_sizes(&fixture), vec![1000, 1]);
}

#[tokio::test]
async fn an_answer_naming_a_hash_nobody_asked_about_is_a_protocol_violation() {
    // Arrange
    let script = Script::new().on(
        Route::LookupRevisions,
        Answer::json(200, &json!([lookup_item(1), lookup_item(9)])),
    );
    let (api, _fixture) = connected(script).await;

    // Act
    let result = api.lookup_revisions(&hashes(3)).await;

    // Assert
    assert_eq!(
        result,
        Err(SyncError::ProtocolViolation {
            detail: "lookup answer names a hash that was not asked"
        })
    );
}

#[tokio::test]
async fn an_answer_repeating_a_revision_is_a_protocol_violation() {
    // Arrange
    let script = Script::new().on(
        Route::LookupRevisions,
        Answer::json(
            200,
            &json!([lookup_item(2), lookup_item(1), lookup_item(2)]),
        ),
    );
    let (api, _fixture) = connected(script).await;

    // Act
    let result = api.lookup_revisions(&hashes(3)).await;

    // Assert
    assert_eq!(
        result,
        Err(SyncError::ProtocolViolation {
            detail: "lookup answer repeats a revision"
        })
    );
}

#[tokio::test]
async fn two_live_files_with_the_same_bytes_both_come_back_for_one_hash() {
    // Arrange: hash 1 is the current revision of two nodes, as the server's query answers it.
    let mut copy = lookup_item(1);
    copy["revision_id"] = json!(id(0x2001).to_string());
    copy["node_id"] = json!(id(0x3001).to_string());
    let script = Script::new().on(
        Route::LookupRevisions,
        Answer::json(200, &json!([lookup_item(1), copy])),
    );
    let (api, _fixture) = connected(script).await;

    // Act
    let found = api
        .lookup_revisions(&hashes(1))
        .await
        .expect("two revisions of one asked hash");

    // Assert
    let second = RevisionRef {
        revision_id: id(0x2001),
        node_id: id(0x3001),
        ..revision_ref(1)
    };
    assert_eq!(found, vec![revision_ref(1), second]);
}

#[tokio::test]
async fn one_revision_named_for_two_hashes_in_two_chunks_is_a_protocol_violation() {
    // Arrange: the first chunk links hash 1 to its revision; the second chunk (hash 1001) names that same
    // revision for its own hash, which would mark a second local file as backed up by it.
    let mut stolen = lookup_item(1001);
    stolen["revision_id"] = lookup_item(1)["revision_id"].clone();
    let script = Script::new()
        .on(
            Route::LookupRevisions,
            Answer::json(200, &json!([lookup_item(1)])),
        )
        .on(Route::LookupRevisions, Answer::json(200, &json!([stolen])));
    let (api, _fixture) = connected(script).await;

    // Act
    let result = api.lookup_revisions(&hashes(1001)).await;

    // Assert
    assert_eq!(
        result,
        Err(SyncError::ProtocolViolation {
            detail: "lookup answer names one revision for two hashes"
        })
    );
}

#[tokio::test]
async fn a_hash_repeated_in_two_chunks_may_bring_its_revision_twice() {
    // Arrange: the input holds hash 1 at positions 1 and 1001, so an honest server answers it in both chunks.
    let mut input = hashes(LOOKUP_CHUNK as u64);
    input.push(file_hash(1));
    let script = Script::new()
        .on(
            Route::LookupRevisions,
            Answer::json(200, &json!([lookup_item(1)])),
        )
        .on(
            Route::LookupRevisions,
            Answer::json(200, &json!([lookup_item(1)])),
        );
    let (api, _fixture) = connected(script).await;

    // Act
    let found = api
        .lookup_revisions(&input)
        .await
        .expect("the same revision for the same hash");

    // Assert
    assert_eq!(found, vec![revision_ref(1), revision_ref(1)]);
}
