//! The Google Drive run routes (AZ-4723, AZ-4724): a start passes the choices with their defaults ("Keep in sync"
//! on) and answers 201 with the run; a malformed body reaches no port; pause, resume, cancel and the sync switches;
//! the current run, 404 when there is none; and the refusals the page shows (`feature_off`, `reconnect_needed`,
//! `import_state_conflict`).

use contracts::{
    DriveImportChoices, DriveImportError, DriveRun, DriveRunFailure, DriveRunState,
    DriveSkippedFile,
};
use serde_json::json;
use uuid::Uuid;

use super::support::*;
use crate::auth::support::{DEVICE_TOKEN, MEMBER_ACCOUNT, MEMBER_SESSION};

const RUNS: &str = "/api/v1/imports/google-drive/runs";
const CURRENT: &str = "/api/v1/imports/google-drive/runs/current";
const START: &str = "DriveImportService::start";
const ACT: &str = "DriveImportService::act";
const READ: &str = "DriveImportService::current";
const RUN: Uuid = Uuid::from_u128(0xD1);

fn run(state: DriveRunState, failure: Option<DriveRunFailure>) -> DriveRun {
    DriveRun {
        id: RUN,
        state,
        failure,
        choices: DriveImportChoices {
            folders: vec!["f1".to_owned()],
            include_shared: true,
            target: "Google Drive".to_owned(),
            keep_in_sync: true,
        },
        files_total: 3,
        bytes_total: 3000,
        free_bytes: Some(1000),
        files_done: 1,
        bytes_done: 1000,
        already_there: 2,
        skipped: 1,
        first_skipped: vec![DriveSkippedFile {
            path: "Forms/Survey".to_owned(),
            reason: "a Google Form cannot be exported".to_owned(),
        }],
        started_at: WHEN,
        finished_at: None,
    }
}

fn member() -> String {
    format!("{MEMBER_ACCOUNT} {MEMBER_SESSION} Session")
}

#[tokio::test]
async fn a_start_passes_the_choices_with_their_defaults_and_answers_201_with_the_run() {
    // Arrange
    let stack = Stack::start().await;
    for _ in 0..2 {
        stack.script.push(
            START,
            Ok::<_, DriveImportError>(run(DriveRunState::Planning, None)),
        );
    }

    // Act
    let by_device = stack
        .with_token(DEVICE_TOKEN, "POST", RUNS, r#"{"target":"Google Drive"}"#)
        .await;
    let whole = stack
        .as_member("POST", RUNS, r#"{"target":"Google Drive"}"#)
        .await;
    let chosen = stack
        .as_member(
            "POST",
            RUNS,
            r#"{"target":"Imports/Drive","folders":["f1","f2"],"include_shared":true,"keep_in_sync":false}"#,
        )
        .await;

    // Assert
    assert_eq!(
        (by_device.status, whole.status, chosen.status),
        (403, 201, 201)
    );
    assert_eq!(
        whole.json(),
        json!({
            "id": RUN.to_string(),
            "state": "planning",
            "failure": null,
            "choices": {
                "target": "Google Drive", "folders": ["f1"], "include_shared": true, "keep_in_sync": true
            },
            "files_total": 3,
            "bytes_total": 3000,
            "free_bytes": 1000,
            "files_done": 1,
            "bytes_done": 1000,
            "already_there": 2,
            "skipped": 1,
            "first_skipped": [{"path": "Forms/Survey", "reason": "a Google Form cannot be exported"}],
            "started_at": WHEN_TEXT,
            "finished_at": null,
        })
    );
    assert_eq!(
        stack.log(START),
        [
            format!(
                "{START} {} target=Google Drive folders= shared=false sync=true",
                member()
            ),
            format!(
                "{START} {} target=Imports/Drive folders=f1,f2 shared=true sync=false",
                member()
            ),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_malformed_start_or_action_is_400_and_reaches_no_port() {
    // Arrange
    let stack = Stack::start().await;
    let too_many: Vec<String> = (0..1001).map(|index| format!("f{index}")).collect();
    let bodies = [
        (RUNS, "POST", "{}".to_owned()),
        (RUNS, "POST", r#"{"target":1}"#.to_owned()),
        (RUNS, "POST", r#"{"target":"a","other":true}"#.to_owned()),
        (RUNS, "POST", r#"{"target":"a","folders":[""]}"#.to_owned()),
        (
            RUNS,
            "POST",
            r#"{"target":"a","keep_in_sync":"yes"}"#.to_owned(),
        ),
        (
            RUNS,
            "POST",
            json!({"target": "a", "folders": too_many}).to_string(),
        ),
        (
            RUNS,
            "POST",
            json!({"target": "a".repeat(4097)}).to_string(),
        ),
        (CURRENT, "PATCH", r#"{"action":"stop"}"#.to_owned()),
        (
            CURRENT,
            "PATCH",
            r#"{"action":"pause","more":1}"#.to_owned(),
        ),
    ];

    // Act
    let mut statuses = Vec::new();
    for (path, method, body) in &bodies {
        statuses.push(stack.as_member(method, path, body).await.status);
    }

    // Assert
    assert_eq!(statuses, vec![400; bodies.len()]);
    assert!(stack.log(START).is_empty());
    assert!(stack.log(ACT).is_empty());
    stack.stop().await;
}

#[tokio::test]
async fn a_chosen_folder_id_the_port_calls_malformed_is_a_malformed_body() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push(START, Err::<DriveRun, _>(DriveImportError::FolderInvalid));

    // Act
    let answer = stack
        .as_member("POST", RUNS, r#"{"target":"a","folders":["x'y"]}"#)
        .await;

    // Assert
    assert_eq!(answer.status, 400);
    assert_eq!(
        answer.json()["problems"],
        json!([{"field": "body", "problem": "malformed"}])
    );
    stack.stop().await;
}

#[tokio::test]
async fn pause_resume_cancel_and_the_sync_switches_reach_the_port_and_answer_the_run() {
    // Arrange
    let stack = Stack::start().await;
    for state in [
        DriveRunState::Paused,
        DriveRunState::Running,
        DriveRunState::Cancelled,
        DriveRunState::Syncing,
        DriveRunState::Done,
    ] {
        stack
            .script
            .push(ACT, Ok::<_, DriveImportError>(run(state, None)));
    }

    // Act
    let mut states = Vec::new();
    for action in ["pause", "resume", "cancel", "sync_on", "sync_off"] {
        let answer = stack
            .as_member("PATCH", CURRENT, &format!(r#"{{"action":"{action}"}}"#))
            .await;
        assert_eq!(answer.status, 200);
        states.push(answer.json()["state"].clone());
    }

    // Assert
    assert_eq!(
        states,
        [
            json!("paused"),
            json!("running"),
            json!("cancelled"),
            json!("syncing"),
            json!("done")
        ]
    );
    assert_eq!(
        stack.log(ACT),
        [
            format!("{ACT} {} Pause", member()),
            format!("{ACT} {} Resume", member()),
            format!("{ACT} {} Cancel", member()),
            format!("{ACT} {} SyncOn", member()),
            format!("{ACT} {} SyncOff", member()),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_current_run_is_read_and_none_is_404() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        READ,
        Ok::<_, DriveImportError>(Some(run(
            DriveRunState::Failed,
            Some(DriveRunFailure::NoSpace {
                needed: 3000,
                free: 1000,
            }),
        ))),
    );
    stack
        .script
        .push(READ, Ok::<Option<DriveRun>, DriveImportError>(None));

    // Act
    let failed = stack.as_member("GET", CURRENT, "").await;
    let none = stack.as_member("GET", CURRENT, "").await;

    // Assert
    assert_eq!(failed.status, 200);
    assert_eq!(
        (
            failed.json()["state"].clone(),
            failed.json()["failure"].clone()
        ),
        (json!("failed"), json!("no_space"))
    );
    assert_eq!(none.status, 404);
    assert_eq!(none.json()["code"], json!("not_found"));
    stack.stop().await;
}

#[tokio::test]
async fn the_refusals_the_page_shows_keep_their_codes() {
    // Arrange
    let stack = Stack::start().await;
    let refusals = [
        DriveImportError::FeatureOff,
        DriveImportError::NotConnected,
        DriveImportError::ReconnectNeeded,
        DriveImportError::StateConflict,
        DriveImportError::ProviderUnavailable,
    ];
    for refusal in refusals {
        stack.script.push(START, Err::<DriveRun, _>(refusal));
    }

    // Act
    let mut answers = Vec::new();
    for _ in 0..5 {
        let answer = stack
            .as_member("POST", RUNS, r#"{"target":"Google Drive"}"#)
            .await;
        answers.push((answer.status, answer.json()["code"].clone()));
    }

    // Assert
    assert_eq!(
        answers,
        [
            (404, json!("feature_off")),
            (404, json!("not_found")),
            (409, json!("reconnect_needed")),
            (409, json!("import_state_conflict")),
            (503, json!("service_unavailable")),
        ]
    );
    stack.stop().await;
}
