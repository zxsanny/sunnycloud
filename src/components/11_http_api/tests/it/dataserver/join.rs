//! The join exchange (AZ-4516 item 2): public, the code and the key in the body, its own token back once; every
//! refusal alike and counted, and a body larger than an exchange needs is refused before business work.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contracts::{Enrolled, EnrolmentError, RECIPIENT_PUBLIC_KEY_LEN};
use sc_ids::{RawToken, TokenKind};
use serde_json::json;

use super::support::{DATA_SERVER_ID, Stack};

const ENROL: &str = "/api/v1/data-server-enrolments";
const JSON: [(&str, &str); 1] = [("content-type", "application/json")];
const REFUSED_COUNT: &str = "DataServerEnrolment::note_refused_join";

fn exchange(key_len: usize, code: &str) -> Vec<u8> {
    json!({"join_code": code, "public_key": STANDARD.encode(vec![9_u8; key_len])})
        .to_string()
        .into_bytes()
}

fn good() -> Vec<u8> {
    exchange(RECIPIENT_PUBLIC_KEY_LEN, "sc_dsj_one-time")
}

#[tokio::test]
async fn a_good_exchange_answers_the_id_and_the_token_and_reaches_the_port_with_the_code_and_the_key()
 {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerEnrolment::join",
        Ok::<_, EnrolmentError>(Enrolled {
            id: DATA_SERVER_ID,
            token: RawToken::from_presented(TokenKind::DataServerToken, "sc_dsv_fresh".to_owned()),
        }),
    );

    // Act
    let reply = stack.call("POST", ENROL, &JSON, &good()).await;

    // Assert
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.json(),
        json!({"data_server_id": DATA_SERVER_ID, "token": "sc_dsv_fresh"})
    );
    assert_eq!(
        stack.log(),
        [format!(
            "DataServerEnrolment::join (\"sc_dsj_one-time\", {RECIPIENT_PUBLIC_KEY_LEN} key bytes)"
        )]
    );
    assert!(
        stack.data_server_auth.calls().is_empty(),
        "no token is asked for"
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_refused_code_a_malformed_body_and_an_oversized_body_are_the_same_403() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerEnrolment::join",
        Err::<Enrolled, _>(EnrolmentError::JoinRefused),
    );
    let oversized = vec![b' '; 5_000];
    let bodies: Vec<(&str, Vec<u8>)> = vec![
        ("a refused code", good()),
        ("not json", b"not json".to_vec()),
        (
            "a short key",
            exchange(RECIPIENT_PUBLIC_KEY_LEN - 1, "sc_dsj_x"),
        ),
        ("an empty code", exchange(RECIPIENT_PUBLIC_KEY_LEN, "")),
        (
            "an extra member",
            br#"{"join_code":"a","public_key":"AA==","admin":true}"#.to_vec(),
        ),
        ("an oversized body", oversized),
    ];

    // Act
    let mut answers = Vec::new();
    for (name, body) in &bodies {
        answers.push((*name, stack.call("POST", ENROL, &JSON, body).await));
    }

    // Assert
    let first = answers[0].1.problem();
    assert_eq!(first["code"], "forbidden");
    for (name, reply) in &answers {
        assert_eq!(reply.status, 403, "{name}");
        assert_eq!(&reply.problem(), &first, "{name}");
    }
    let log = stack.log();
    let joins = log
        .iter()
        .filter(|line| line.starts_with("DataServerEnrolment::join"))
        .count();
    let counted = log
        .iter()
        .filter(|line| line.as_str() == REFUSED_COUNT)
        .count();
    assert_eq!(
        joins, 1,
        "only the well-formed exchange reaches the port: {log:?}"
    );
    assert_eq!(
        counted, 5,
        "every refusal the route made itself is counted: {log:?}"
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_body_over_the_auth_class_limit_is_refused_by_the_limit_before_the_route_reads_it() {
    // Arrange
    let stack = Stack::start().await;
    let huge = vec![b' '; 17 * 1024];

    // Act
    let reply = stack.call("POST", ENROL, &JSON, &huge).await;

    // Assert
    assert_eq!(
        (reply.status, reply.code()),
        (413, "size_too_large".to_owned())
    );
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    stack.stop().await;
}

#[tokio::test]
async fn the_token_and_the_code_appear_only_in_the_answer_that_hands_them_over() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerEnrolment::join",
        Err::<Enrolled, _>(EnrolmentError::JoinRefused),
    );

    // Act
    let reply = stack.call("POST", ENROL, &JSON, &good()).await;

    // Assert
    let text = String::from_utf8_lossy(&reply.body).into_owned();
    assert!(!text.contains("sc_dsj_one-time"), "{text}");
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    stack.stop().await;
}
