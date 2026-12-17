//! Uploads into an item another user shares with the caller (AZ-4673, `user_shares.md`): they reach 03 for the
//! owner's tree and this member, and a save carries the member's name.

use contracts::{
    BatchEntryResult, BatchResult, BlockAck, CommitServiceError, Committed, PeopleError, Person,
    SharedScope, Staged, StartUploadOutcome, Started, UploadError, UploadState, UserShareError,
};
use uuid::Uuid;

use super::received_support::*;
use super::support::*;
use crate::auth::support::{MEMBER_ACCOUNT, MEMBER_TOKEN};
use crate::worker::support::Reply;

const START: &str = "SharedUploads::start_upload";
const STATE: &str = "SharedUploads::get_upload";
const ABORT: &str = "SharedUploads::abort_upload";
const BLOCK: &str = "SharedUploads::put_block";
const STAGE: &str = "SharedUploads::stage_small";
const COMMIT: &str = "SharedUploads::commit_upload";
const BATCH: &str = "SharedUploads::commit_batch";
const NAMES: &str = "PeopleDirectory::describe";

const UPLOAD: Uuid = Uuid::from_u128(0xF4);
const STAGED_KEY: Uuid = Uuid::from_u128(0xF5);
const COMMIT_ID: Uuid = Uuid::from_u128(0xF6);

/// Every upload route with a body it accepts and its port method.
fn uploads() -> [(&'static str, String, String, &'static str); 7] {
    let upload = path(&format!("/uploads/{UPLOAD}"));
    let hash = "ab".repeat(32);
    let start =
        format!(r#"{{"parent_id":"{NODE}","name":"a.bin","declared_size":4,"client_key":"k"}}"#);
    let commit = format!(
        r#"{{"upload_id":"{UPLOAD}","parent_id":"{NODE}","name":"a.bin","blocklist":["{hash}"]}}"#
    );
    let batch = format!(
        r#"{{"commit_id":"{COMMIT_ID}","entries":[{{"staged_key":"{STAGED_KEY}","parent_id":"{NODE}","name":"b.txt"}}]}}"#
    );
    [
        ("POST", path("/uploads"), start, START),
        ("GET", upload.clone(), String::new(), STATE),
        (
            "PUT",
            format!("{upload}/blocks/0"),
            "data".to_owned(),
            BLOCK,
        ),
        ("DELETE", upload, String::new(), ABORT),
        (
            "PUT",
            path(&format!("/staged-uploads/{STAGED_KEY}")),
            "data".to_owned(),
            STAGE,
        ),
        ("POST", path("/commits"), commit, COMMIT),
        ("POST", path("/commits:batch"), batch, BATCH),
    ]
}

async fn send(stack: &Stack, token: &str, method: &str, route: &str, body: &str) -> Reply {
    let (auth, hash) = (bearer(token), "ab".repeat(32));
    let mut headers = vec![("authorization", auth.as_str())];
    if method == "PUT" {
        headers.push(("x-blake3", hash.as_str()));
    }
    stack.call(method, route, &headers, body).await
}

fn name_of_the_member(stack: &Stack) {
    let person = Person {
        id: MEMBER_ACCOUNT,
        name: "Mia".to_owned(),
        active: true,
        joined_at: None,
    };
    stack.script.push(NAMES, Ok::<_, PeopleError>(vec![person]));
}

fn committed() -> Committed {
    Committed {
        node_id: NODE,
        revision_id: REVISION,
        conflict_copy: None,
    }
}

/// What 03 answers to one call of `key`: `refusal`, or what it answers an editor.
fn answer(stack: &Stack, key: &'static str, refusal: Option<fn() -> UploadError>) {
    fn result<T>(value: T, refusal: Option<fn() -> UploadError>) -> Result<T, UploadError> {
        refusal.map_or(Ok(value), |error| Err(error()))
    }
    fn commit<T>(value: T, refused: bool) -> Result<T, CommitServiceError> {
        if refused {
            return Err(CommitServiceError::Forbidden);
        }
        Ok(value)
    }
    let script = &stack.script;
    match key {
        START => script.push(
            key,
            result(
                StartUploadOutcome::Started(Started {
                    upload_id: UPLOAD,
                    need_blocks: vec![0],
                    block_size: 2 << 20,
                    lane_limit: 4,
                    expires_at: WHEN,
                }),
                refusal,
            ),
        ),
        STATE => script.push(
            key,
            result(
                UploadState {
                    need_blocks: vec![0],
                    received_count: 0,
                    expires_at: WHEN,
                },
                refusal,
            ),
        ),
        ABORT => script.push(key, result((), refusal)),
        BLOCK => script.push(key, result(BlockAck, refusal)),
        STAGE => script.push(
            key,
            result(
                Staged {
                    staged_key: STAGED_KEY,
                    size: 4,
                },
                refusal,
            ),
        ),
        COMMIT => script.push(key, commit(committed(), refusal.is_some())),
        _ => script.push(
            key,
            commit(
                BatchResult {
                    per_entry: vec![BatchEntryResult::Committed(committed())],
                },
                refusal.is_some(),
            ),
        ),
    }
}

#[tokio::test]
async fn an_editor_uploads_into_the_owners_tree_and_saves_in_their_own_name() {
    // Arrange
    let stack = Stack::start().await;
    let mut statuses = Vec::new();

    // Act
    for (method, route, body, key) in uploads() {
        open_share(&stack);
        if key == COMMIT || key == BATCH {
            name_of_the_member(&stack);
        }
        answer(&stack, key, None);
        let reply = send(&stack, MEMBER_TOKEN, method, &route, &body).await;
        statuses.push((key, reply.status));
    }

    // Assert
    assert_eq!(
        statuses,
        [
            (START, 200),
            (STATE, 200),
            (BLOCK, 204),
            (ABORT, 204),
            (STAGE, 200),
            (COMMIT, 200),
            (BATCH, 200),
        ]
    );
    let hash = "ab".repeat(32);
    let calls = stack.log("SharedUploads");
    let expected = [
        in_share(START, "(StartUpload { parent_id: "),
        in_share(STATE, &format!("({UPLOAD},)")),
        in_share(BLOCK, &format!("({UPLOAD}, 0, \"{hash}\", 4, 4)")),
        in_share(ABORT, &format!("({UPLOAD},)")),
        in_share(STAGE, &format!("({STAGED_KEY}, Some(\"{hash}\"), 4, 4)")),
        in_share(COMMIT, "(\"Mia\", CommitUpload { upload_id: "),
        in_share(BATCH, "(\"Mia\", BatchCommit { commit_id: "),
    ];
    assert_eq!(calls.len(), expected.len());
    for (call, start) in calls.iter().zip(&expected) {
        assert!(call.starts_with(start), "{call}");
    }
    stack.stop().await;
}

#[tokio::test]
async fn a_viewer_gets_403_and_after_the_end_of_the_share_404() {
    // Arrange
    let stack = Stack::start().await;

    for (method, route, body, key) in uploads() {
        open_share(&stack);
        if key == COMMIT || key == BATCH {
            name_of_the_member(&stack);
        }
        answer(&stack, key, Some(|| UploadError::Forbidden));

        // Act
        let viewer = send(&stack, MEMBER_TOKEN, method, &route, &body).await;
        stack
            .script
            .push(OPEN_SHARE, Err::<SharedScope, _>(UserShareError::NotFound));
        let ended = send(&stack, MEMBER_TOKEN, method, &route, &body).await;

        // Assert
        assert_eq!(
            (viewer.status, viewer.code().as_str()),
            (403, "forbidden"),
            "{key}"
        );
        assert_eq!(
            (ended.status, ended.code().as_str()),
            (404, "not_found"),
            "{key}"
        );
    }
    assert_eq!(stack.log("SharedUploads").len(), uploads().len());
    stack.stop().await;
}

#[tokio::test]
async fn a_device_token_and_a_malformed_request_reach_no_service() {
    // Arrange
    let stack = Stack::start().await;
    let malformed = [
        ("POST", path("/uploads"), "{}"),
        ("GET", path("/uploads/7"), ""),
        ("PUT", path(&format!("/uploads/{UPLOAD}/blocks/x")), "data"),
        ("PUT", path("/staged-uploads/7"), "data"),
        ("POST", path("/commits"), "{}"),
        ("POST", path("/commits:batch"), "{}"),
    ];

    // Act
    let mut by_device = Vec::new();
    for (method, route, body, _) in uploads() {
        let token = crate::auth::support::DEVICE_TOKEN;
        by_device.push(send(&stack, token, method, &route, &body).await.status);
    }
    let mut refused = Vec::new();
    for (method, route, body) in &malformed {
        refused.push(send(&stack, MEMBER_TOKEN, method, route, body).await.status);
    }

    // Assert
    assert_eq!(by_device, [403; 7]);
    assert_eq!(refused, [400; 6]);
    assert_eq!(stack.order(), Vec::<String>::new());
    stack.stop().await;
}
