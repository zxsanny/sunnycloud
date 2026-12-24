//! A visitor's upload routes (AZ-4788, ADR-027): each request opens the link first, no answer carries an id or a name of
//! the folder, and a malformed or refused one reaches no upload.

use contracts::*;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use uuid::Uuid;

use super::support::*;
use crate::harness::wait_until;
use crate::worker::support::Reply;

const UPLOAD: Uuid = Uuid::from_u128(0xF4);
const STAGED_KEY: Uuid = Uuid::from_u128(0xF5);

/// Every route with a body it accepts and its port method.
fn routes() -> [(&'static str, String, String, &'static str); 7] {
    let upload = link(&format!("/uploads/{UPLOAD}"));
    let hash = "ab".repeat(32);
    let start = format!(r#"{{"name":"a.bin","declared_size":4,"client_key":"{UPLOAD}"}}"#);
    let commit = format!(r#"{{"upload_id":"{UPLOAD}","name":"a.bin","blocklist":["{hash}"]}}"#);
    let batch = format!(
        r#"{{"commit_id":"{UPLOAD}","entries":[{{"staged_key":"{STAGED_KEY}","name":"b.txt"}}]}}"#
    );
    [
        ("POST", link("/uploads"), start, "LinkUploads::start_upload"),
        (
            "GET",
            upload.clone(),
            String::new(),
            "LinkUploads::get_upload",
        ),
        (
            "PUT",
            format!("{upload}/blocks/0"),
            "data".to_owned(),
            "LinkUploads::put_block",
        ),
        ("DELETE", upload, String::new(), "LinkUploads::abort_upload"),
        (
            "PUT",
            link(&format!("/staged-uploads/{STAGED_KEY}")),
            "data".to_owned(),
            "LinkUploads::stage_small",
        ),
        (
            "POST",
            link("/commits"),
            commit,
            "LinkUploads::commit_upload",
        ),
        (
            "POST",
            link("/commits:batch"),
            batch,
            "LinkUploads::commit_batch",
        ),
    ]
}

async fn send(stack: &Stack, method: &str, route: &str, body: &str) -> Reply {
    let hash = "ab".repeat(32);
    let headers = [("x-blake3", hash.as_str())];
    let headers = if method == "PUT" { &headers[..] } else { &[] };
    stack.call(method, route, headers, body).await
}

fn open_link(stack: &Stack) {
    stack
        .script
        .push(AUTHORIZE_UPLOAD, Ok::<_, PublicShareError>(upload_scope()));
}

#[tokio::test]
async fn a_visitor_without_an_account_sends_a_file_and_hears_only_that_it_was_received() {
    // Arrange
    let stack = Stack::start().await;
    for _ in 0..3 {
        open_link(&stack);
    }
    stack.script.push(
        "LinkUploads::start_upload",
        Ok::<_, UploadError>(LinkUploadOutcome::Received),
    );
    stack.script.push(
        "LinkUploads::commit_upload",
        Ok::<(), CommitServiceError>(()),
    );
    stack.script.push(
        "LinkUploads::commit_batch",
        Ok::<Vec<Result<(), EntryError>>, CommitServiceError>(vec![
            Ok(()),
            Err(EntryError::UploadNotFound),
        ]),
    );
    let routes = routes();

    // Act
    let mut answers = Vec::new();
    for index in [0, 5, 6] {
        let (method, route, body, _) = &routes[index];
        let reply = send(&stack, method, route, body).await;
        answers.push((
            reply.status,
            String::from_utf8_lossy(&reply.body).into_owned(),
        ));
    }

    // Assert
    let received = (200, r#"{"outcome":"received"}"#.to_owned());
    assert_eq!(answers[0], received);
    assert_eq!(answers[1], received);
    let batch: serde_json::Value = serde_json::from_str(&answers[2].1).expect("JSON");
    assert_eq!(
        batch,
        serde_json::json!({"entries": [
            {"status": "received"},
            {"status": "entry_error", "code": "upload_session_gone"},
        ]})
    );
    let calls = stack.log("LinkUploads::start_upload");
    assert!(calls[0].contains(&NODE.to_string()), "{calls:?}");
    stack.stop().await;
}

#[tokio::test]
async fn a_dead_or_locked_link_refuses_every_route_before_any_upload() {
    // Arrange
    let stack = Stack::start().await;
    let refusals: [(fn() -> PublicShareError, u16); 3] = [
        (|| PublicShareError::NotFound, 404),
        (|| PublicShareError::PasswordRequired, 401),
        (
            || PublicShareError::RateLimited {
                retry_after: std::time::Duration::from_secs(9),
            },
            429,
        ),
    ];

    // Act
    let mut answers = Vec::new();
    for (refusal, expected) in refusals {
        for (method, route, body, _) in routes() {
            stack
                .script
                .push(AUTHORIZE_UPLOAD, Err::<UploadLinkScope, _>(refusal()));
            let reply = send(&stack, method, &route, &body).await;
            answers.push((method, route, reply.status, expected));
        }
    }

    // Assert
    for (method, route, status, expected) in answers {
        assert_eq!(status, expected, "{method} {route}");
    }
    assert_eq!(stack.log("LinkUploads::"), Vec::<String>::new());
    stack.stop().await;
}

#[tokio::test]
async fn a_request_that_names_a_place_or_an_easy_key_is_refused() {
    // Arrange
    let stack = Stack::start().await;
    let bodies = [
        (
            "/uploads",
            format!(
                r#"{{"parent_id":"{NODE}","name":"a","declared_size":4,"client_key":"{UPLOAD}"}}"#
            ),
        ),
        (
            "/uploads",
            format!(
                r#"{{"base_revision":"{REVISION}","name":"a","declared_size":4,"client_key":"{UPLOAD}"}}"#
            ),
        ),
        (
            "/uploads",
            format!(
                r#"{{"content_hash":"{}","name":"a","declared_size":4,"client_key":"{UPLOAD}"}}"#,
                "ab".repeat(32)
            ),
        ),
        (
            "/uploads",
            r#"{"name":"a","declared_size":4,"client_key":"1"}"#.to_owned(),
        ),
        (
            "/commits",
            format!(r#"{{"parent_id":"{NODE}","upload_id":"{UPLOAD}","name":"a","blocklist":[]}}"#),
        ),
        (
            "/commits:batch",
            format!(
                r#"{{"commit_id":"{UPLOAD}","entries":[{{"staged_key":"{STAGED_KEY}","parent_id":"{NODE}","name":"b"}}]}}"#
            ),
        ),
    ];

    // Act
    let mut statuses = Vec::new();
    for (tail, body) in &bodies {
        open_link(&stack);
        statuses.push(send(&stack, "POST", &link(tail), body).await.status);
    }

    // Assert
    assert_eq!(statuses, vec![400; bodies.len()]);
    assert_eq!(stack.log("LinkUploads::"), Vec::<String>::new());
    stack.stop().await;
}

#[tokio::test]
async fn a_visitor_is_told_apart_only_that_the_link_is_full_or_cannot_receive() {
    // Arrange
    let stack = Stack::start().await;
    let (method, route, body, key) = &routes()[0];
    let mut codes = Vec::new();

    // Act
    for refusal in [UploadError::LinkFull, UploadError::CannotReceive] {
        open_link(&stack);
        stack.script.push(key, Err::<LinkUploadOutcome, _>(refusal));
        let reply = send(&stack, method, route, body).await;
        codes.push((reply.status, reply.code()));
    }

    // Assert
    assert_eq!(
        codes,
        [
            (507, "upload_link_full".to_owned()),
            (507, "cannot_receive".to_owned()),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn visitors_at_once_take_no_more_than_the_places_of_an_owners_links() {
    // Arrange: 16 requests, the cap, whose bodies never come.
    let stack = Stack::start().await;
    let head = format!(
        "POST {} HTTP/1.1\r\nhost: sunnycloud.test\r\ncontent-type: application/json\r\ncontent-length: 9\r\n\r\n",
        link("/commits:batch")
    );
    let mut held = Vec::new();
    for _ in 0..16 {
        open_link(&stack);
        let mut stream = TcpStream::connect(stack.public).await.expect("connect");
        stream.write_all(head.as_bytes()).await.expect("head");
        held.push(stream);
    }
    wait_until("every held request at its link", || async {
        stack.log(AUTHORIZE_UPLOAD).len() == 16
    })
    .await;

    // Act
    let mut refused = Vec::new();
    for (method, route, body, port) in routes() {
        if ["LinkUploads::get_upload", "LinkUploads::put_block"].contains(&port) {
            continue;
        }
        open_link(&stack);
        let reply = send(&stack, method, &route, &body).await;
        refused.push((port, reply.status, reply.json()["code"].to_string()));
    }
    drop(held);

    // Assert
    assert_eq!(refused.len(), 5);
    for (port, status, code) in &refused {
        assert_eq!((*status, code.as_str()), (503, "\"overloaded\""), "{port}");
        assert!(stack.log(port).is_empty(), "{port}");
    }
    stack.stop().await;
}
