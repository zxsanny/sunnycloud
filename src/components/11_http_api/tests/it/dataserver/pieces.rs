//! The repair offer in pieces (AZ-4516 item 3): the route binds the data server from the token, the blob and the
//! offset from the path, the stated length from the query and the piece from the body, and answers what 21 says.

use contracts::{PieceOutcome, RepairIntakeError, RepairOutcome};
use serde_json::json;

use super::support::{BLOB, DATA_SERVER_ID, Stack, blob_uuid};

fn piece_path(offset: u64, query: &str) -> String {
    format!("/api/v1/data-server/repair-offers/{BLOB}/pieces/{offset}{query}")
}

fn logged(offset: u64, stored_len: u64, bytes: usize) -> String {
    format!(
        "RepairIntake::offer_piece ({DATA_SERVER_ID}, {}, {stored_len}, {offset}, {bytes} bytes)",
        blob_uuid()
    )
}

#[tokio::test]
async fn a_piece_reaches_the_port_with_its_offset_length_and_bytes_and_the_answer_is_the_staged_length_or_the_decision()
 {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "RepairIntake::offer_piece",
        Ok::<_, RepairIntakeError>(PieceOutcome::Staged { received: 4 }),
    );
    stack.script.push(
        "RepairIntake::offer_piece",
        Ok::<_, RepairIntakeError>(PieceOutcome::Finished(RepairOutcome::Repaired)),
    );
    stack.script.push(
        "RepairIntake::offer_piece",
        Ok::<_, RepairIntakeError>(PieceOutcome::Finished(RepairOutcome::KeptHeld)),
    );

    // Act
    let staged = stack
        .as_data_server("PUT", &piece_path(0, "?stored_len=10"), &[], b"0123")
        .await;
    let done = stack
        .as_data_server("PUT", &piece_path(4, "?stored_len=10"), &[], b"456789")
        .await;
    let probe = stack
        .as_data_server("PUT", &piece_path(0, "?stored_len=10"), &[], b"")
        .await;

    // Assert
    assert_eq!(staged.status, 200);
    assert_eq!(staged.json(), json!({"status": "staged", "received": 4}));
    assert_eq!(
        done.json(),
        json!({"status": "done", "outcome": "repaired"})
    );
    assert_eq!(
        probe.json(),
        json!({"status": "done", "outcome": "kept_held"})
    );
    assert_eq!(
        stack.log(),
        [logged(0, 10, 4), logged(4, 10, 6), logged(0, 10, 0)]
    );
    stack.stop().await;
}

#[tokio::test]
async fn an_offer_for_a_file_that_needs_no_repair_is_412_with_its_own_code() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "RepairIntake::offer_piece",
        Err::<PieceOutcome, _>(RepairIntakeError::NotEligible),
    );

    // Act
    let reply = stack
        .as_data_server("PUT", &piece_path(0, "?stored_len=3"), &[], b"abc")
        .await;

    // Assert
    assert_eq!(
        (reply.status, reply.code()),
        (412, "precondition_failed".to_owned())
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_piece_without_a_stated_length_or_with_ids_that_are_not_numbers_never_reaches_the_port() {
    // Arrange
    let stack = Stack::start().await;
    let bad_blob = "/api/v1/data-server/repair-offers/not-a-uuid/pieces/0?stored_len=3";
    let bad_offset = format!("/api/v1/data-server/repair-offers/{BLOB}/pieces/first?stored_len=3");

    // Act
    let replies = [
        stack
            .as_data_server("PUT", &piece_path(0, ""), &[], b"abc")
            .await,
        stack
            .as_data_server("PUT", &piece_path(0, "?stored_len=lots"), &[], b"abc")
            .await,
        stack.as_data_server("PUT", bad_blob, &[], b"abc").await,
        stack.as_data_server("PUT", &bad_offset, &[], b"abc").await,
    ];

    // Assert
    for reply in &replies {
        assert_eq!(reply.status, 400);
    }
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    stack.stop().await;
}

#[tokio::test]
async fn a_piece_put_on_a_get_or_a_get_put_on_a_piece_route_is_405() {
    // Arrange
    let stack = Stack::start().await;

    // Act
    let get = stack
        .as_data_server("GET", &piece_path(0, "?stored_len=3"), &[], b"")
        .await;
    let post = stack
        .as_data_server("POST", &piece_path(0, "?stored_len=3"), &[], b"abc")
        .await;

    // Assert
    assert_eq!((get.status, post.status), (405, 405));
    stack.stop().await;
}
