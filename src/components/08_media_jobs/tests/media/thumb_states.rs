//! AZ-3844 AC-1 (IT-08-14) and the states half of AC-3 (ST-08-4): `ThumbnailStates::states` answers one state
//! per asked hash from two batched probes, and nothing of another account.

use std::collections::HashMap;

use contracts::{ThumbState, ThumbnailStateSource};
use media_api::{JobPlanner, ThumbnailStates};
use media_shared::policy::CURRENT_PARAMS_VERSION;
use sc_ids::FileHash;
use sqlx::Connection;
use uuid::Uuid;

use crate::media::derived_support::{bulk_derived, bulk_jobs, replica};
use crate::media::queue_support::hash;
use crate::media::support::{Fixture, account, account_with_revision};
use sc_testdb::statements::StatementLog;

fn source(fixture: &Fixture) -> ThumbnailStates {
    ThumbnailStates::new(
        fixture.api.clone(),
        JobPlanner::new(CURRENT_PARAMS_VERSION, 200),
    )
}

fn range(from: u32, to: u32) -> Vec<FileHash> {
    (from..to).map(hash).collect()
}

/// The AC-1 account: hashes 0..400 with a `thumb` row (and the finished job), 400..550 with queued or running
/// `stills` jobs, 550..700 with queued `poster` jobs, 700..800 dead, 800..1000 with no job (SVG, unsupported);
/// plus a `thumb` row at another params version and a `transcode` job (neither makes a thumbnail state).
async fn seed_states(fixture: &Fixture, account_id: Uuid) {
    let mut admin = fixture.db.admin().await;
    replica(&mut admin).await;
    bulk_derived(&mut admin, account_id, &range(0, 400), "thumb", 1).await;
    bulk_jobs(
        &mut admin,
        account_id,
        &range(0, 400),
        "stills",
        "succeeded",
    )
    .await;
    bulk_jobs(&mut admin, account_id, &range(400, 475), "stills", "queued").await;
    bulk_jobs(
        &mut admin,
        account_id,
        &range(475, 550),
        "stills",
        "running",
    )
    .await;
    bulk_jobs(&mut admin, account_id, &range(550, 700), "poster", "queued").await;
    bulk_jobs(&mut admin, account_id, &range(700, 800), "stills", "dead").await;
    bulk_derived(&mut admin, account_id, &range(800, 850), "thumb", 2).await;
    bulk_jobs(
        &mut admin,
        account_id,
        &range(850, 900),
        "transcode",
        "queued",
    )
    .await;
    admin.close().await.expect("close admin connection");
}

fn expected(hashes: &[FileHash]) -> HashMap<FileHash, ThumbState> {
    hashes
        .iter()
        .enumerate()
        .map(|(n, hash)| {
            let state = match n {
                0..400 => ThumbState::Ready,
                400..700 => ThumbState::Pending,
                700..800 => ThumbState::Failed,
                _ => ThumbState::None,
            };
            (*hash, state)
        })
        .collect()
}

fn is_probe(sql: &str) -> bool {
    !matches!(sql.trim(), "BEGIN" | "COMMIT") && !sql.contains("set_config")
}

#[tokio::test]
async fn states_of_1000_hashes_match_the_seeded_states_in_two_statements() {
    // Arrange
    let fixture = Fixture::new().await;
    let a = Uuid::new_v4();
    let vault = hash(5_000);
    let unknown = hash(5_001);
    let mut conn = fixture.owner_conn().await;
    account_with_revision(&mut conn, a, vault.as_bytes()).await;
    conn.close().await.expect("close owner connection");
    seed_states(&fixture, a).await;
    let mut hashes = range(0, 1_000);
    hashes.extend([vault, unknown]);
    let states = source(&fixture);
    let log = StatementLog::install();

    // Act
    let answer = states.states(a, &hashes).await.expect("states");

    // Assert
    let probes: Vec<String> = log.take().into_iter().filter(|sql| is_probe(sql)).collect();
    let mut want = expected(&hashes[..1_000]);
    want.insert(vault, ThumbState::None);
    want.insert(unknown, ThumbState::None);
    assert_eq!(answer, want);
    assert_eq!(probes.len(), 2, "{probes:#?}");
    assert!(probes[0].contains("FROM derived"), "{probes:#?}");
    assert!(probes[1].contains("FROM jobs"), "{probes:#?}");
    drop(states);
    fixture.finish().await;
}

#[tokio::test]
async fn another_account_sees_no_state_of_the_hashes_of_a() {
    // Arrange
    let fixture = Fixture::new().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let mut conn = fixture.owner_conn().await;
    account(&mut conn, a).await;
    account(&mut conn, b).await;
    conn.close().await.expect("close owner connection");
    seed_states(&fixture, a).await;
    let hashes = range(0, 1_000);
    let states = source(&fixture);

    // Act
    let answer = states.states(b, &hashes).await.expect("states");

    // Assert
    assert_eq!(answer.len(), 1_000);
    assert!(answer.values().all(|state| *state == ThumbState::None));
    drop(states);
    fixture.finish().await;
}

#[tokio::test]
async fn no_hash_answers_an_empty_map_without_a_statement() {
    // Arrange
    let fixture = Fixture::new().await;
    let states = source(&fixture);
    let log = StatementLog::install();

    // Act
    let answer = states.states(Uuid::new_v4(), &[]).await.expect("states");

    // Assert
    assert!(answer.is_empty());
    assert!(log.take().is_empty());
    drop(states);
    fixture.finish().await;
}
