//! What the routes read and answer.

use contracts::*;
use sc_ids::{RawToken, TokenKind};
use serde_json::json;
use uuid::Uuid;

use super::support::{BLOB, Stack};
use crate::auth::support::ADMIN_TOKEN;
use crate::harness::storage_machines::{MACHINE_ID, MACHINE_TOKEN};

const JOINS: &str = "/api/v1/storage-machine-joins";

fn blob() -> Uuid {
    Uuid::parse_str(BLOB).expect("a uuid")
}

#[tokio::test]
async fn a_join_returns_the_token_once_and_every_refusal_is_alike_and_counted() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "StorageLending::join",
        Ok::<_, LendingError>(JoinedStorageMachine {
            id: MACHINE_ID,
            token: RawToken::from_presented(
                TokenKind::StorageMachineToken,
                MACHINE_TOKEN.to_owned(),
            ),
        }),
    );
    stack.script.push(
        "StorageLending::join",
        Err::<JoinedStorageMachine, _>(LendingError::JoinRefused),
    );
    let good = br#"{"join_code":"sc_smj_x"}"#;
    let large = format!(r#"{{"join_code":"{}"}}"#, "x".repeat(4000));

    // Act
    let joined = stack.call("POST", JOINS, &[], good).await;
    let unknown = stack.call("POST", JOINS, &[], good).await;
    let garbage = stack.call("POST", JOINS, &[], b"garbage").await;
    let oversized = stack.call("POST", JOINS, &[], large.as_bytes()).await;

    // Assert
    assert_eq!(joined.status, 200);
    assert_eq!(
        joined.json(),
        json!({"storage_machine_id": MACHINE_ID, "token": MACHINE_TOKEN})
    );
    for reply in [&unknown, &garbage, &oversized] {
        assert_eq!(reply.status, 403);
        assert_eq!(reply.problem(), unknown.problem());
    }
    assert_eq!(
        stack.script.log(),
        [
            "StorageLending::join (sc_smj_x)",
            "StorageLending::join (sc_smj_x)",
            "StorageLending::note_refused_join",
            "StorageLending::note_refused_join",
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn work_carries_the_space_report_in_and_every_list_out() {
    // Arrange
    let stack = Stack::start().await;
    let file = LentFile {
        blob_id: blob(),
        stored_len: 7,
    };
    stack.script.push(
        "LentCopies::work",
        Ok::<_, LentCopyError>(LentWork::Some {
            erase: vec![blob()],
            fetch: vec![file],
            questions: vec![CopyQuestion {
                id: MACHINE_ID,
                blob_id: blob(),
                key: [1; 32],
            }],
            offer: vec![file],
        }),
    );
    let report = br#"{"limit_bytes":10,"used_bytes":1,"free_bytes":9}"#;

    // Act
    let path = "/api/v1/storage-machine/work-orders";
    let reply = stack.as_token(MACHINE_TOKEN, "POST", path, report).await;
    let negative = br#"{"limit_bytes":-1,"used_bytes":1,"free_bytes":9}"#;
    let refused = stack.as_token(MACHINE_TOKEN, "POST", path, negative).await;

    // Assert
    let file = json!({"blob_id": BLOB, "stored_len": 7});
    assert_eq!(
        reply.json(),
        json!({
            "erase_everything": false,
            "erase": [BLOB],
            "fetch": [file],
            "questions": [{
                "id": MACHINE_ID,
                "blob_id": BLOB,
                "key": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=",
            }],
            "offer": [file],
        })
    );
    assert_eq!(refused.status, 400);
    assert_eq!(stack.script.log().len(), 1);
    stack.stop().await;
}

#[tokio::test]
async fn stored_bytes_need_one_closed_range_and_the_ports_refusals_have_their_codes() {
    // Arrange
    let stack = Stack::start().await;
    let path = format!("/api/v1/storage-machine/stored-blobs/{BLOB}");
    let bearer = format!("Bearer {MACHINE_TOKEN}");
    let with = |range: &'static str| [("authorization", bearer.clone()), ("range", range.into())];
    let call = async |range: &'static str| {
        let headers = with(range);
        let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
        stack.call("GET", &path, &headers, b"").await
    };
    stack.script.push(
        "LentCopies::open",
        Ok::<_, LentCopyError>(crate::dataserver::stored_bytes(b"abc")),
    );
    stack.script.push(
        "LentCopies::open",
        Err::<ByteStream, _>(LentCopyError::NotAvailable),
    );

    // Act
    let whole = stack.as_token(MACHINE_TOKEN, "GET", &path, b"").await;
    let open_ended = call("bytes=5-").await;
    let good = call("bytes=0-2").await;
    let gone = call("bytes=0-2").await;

    // Assert
    assert_eq!((whole.status, open_ended.status), (416, 416));
    assert_eq!(good.status, 206);
    assert_eq!(good.body, b"abc");
    assert_eq!(gone.status, 404);
    assert_eq!(
        stack.script.log(),
        vec![format!("LentCopies::open ({MACHINE_ID}, {BLOB}, 0-2)"); 2]
    );
    stack.stop().await;
}

#[tokio::test]
async fn reports_reach_the_port_and_a_malformed_one_does_not() {
    // Arrange
    let stack = Stack::start().await;
    for port in ["LentCopies::held", "LentCopies::answer"] {
        stack.script.push(port, Ok::<(), LentCopyError>(()));
    }
    let held = format!(r#"{{"files":[{{"blob_id":"{BLOB}","stored_len":7}}]}}"#);
    let answer =
        |digest: &str| format!(r#"{{"answers":[{{"question_id":"{BLOB}","digest":"{digest}"}}]}}"#);
    let full = answer("AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=");
    let short = answer("AQE=");
    let send = async |path: &str, body: &str| {
        let path = format!("/api/v1/storage-machine/{path}");
        let reply = stack.as_token(MACHINE_TOKEN, "POST", &path, body.as_bytes());
        reply.await.status
    };

    // Act
    let statuses = [
        send("held-copies", &held).await,
        send("answers", &full).await,
        send("answers", &short).await,
        send("lost-copies", r#"{"blob_ids":["x"]}"#).await,
    ];

    // Assert
    assert_eq!(statuses, [204, 204, 400, 400]);
    assert_eq!(stack.script.log().len(), 2);
    stack.stop().await;
}

#[tokio::test]
async fn an_administrator_allows_a_person_and_releases_the_stop() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push("StorageLending::allow", Ok::<(), LendingError>(()));
    stack
        .script
        .push("LentEraseStop::release", Ok::<(), EraseStopError>(()));
    let permission = format!("/api/v1/admin/users/{BLOB}/storage-lending");

    // Act
    let allowed = stack
        .as_token(ADMIN_TOKEN, "PUT", &permission, br#"{"may_lend":true}"#)
        .await;
    let released = stack
        .as_token(
            ADMIN_TOKEN,
            "POST",
            "/api/v1/admin/storage-erase-releases",
            b"{}",
        )
        .await;

    // Assert
    assert_eq!((allowed.status, released.status), (204, 204));
    assert_eq!(
        stack.script.log(),
        [
            format!("StorageLending::allow ({BLOB}, true)"),
            "LentEraseStop::release ()".to_owned(),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_piece_of_a_copy_asked_back_goes_to_the_intake_of_the_computer_the_token_named() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "RepairIntake::offer_piece",
        Ok::<_, RepairIntakeError>(PieceOutcome::Staged { received: 3 }),
    );
    let path = format!("/api/v1/storage-machine/repair-offers/{BLOB}/pieces/0?stored_len=9");

    // Act
    let reply = stack.as_token(MACHINE_TOKEN, "PUT", &path, b"abc").await;

    // Assert
    assert_eq!(reply.json(), json!({"status": "staged", "received": 3}));
    assert_eq!(
        stack.script.log(),
        [format!(
            "RepairIntake::offer_piece ({MACHINE_ID}, {BLOB}, 9, 0)"
        )]
    );
    stack.stop().await;
}
