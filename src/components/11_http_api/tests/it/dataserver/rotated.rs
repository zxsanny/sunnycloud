//! The rotated token header and the `Date` header (AZ-4516 item 1): a token minted by a rotation goes out only in
//! the `Sunnycloud-Rotated-Token` header of the answer to the request that minted it, never in a log, and every
//! answer carries the standard `Date` the data server's clock hold reads.

use std::sync::{Arc, Mutex};

use contracts::{CopySourceError, WantedPage};
use sc_clock::SystemClock;
use sc_observability::logging::Level;
use sc_observability::{Component, LineSink, LogConfig, LogFormat, subscriber};

use super::support::{DATA_SERVER_ID, ROTATED_TOKEN, ROTATING_TOKEN, Stack};
use crate::harness::data_servers::DATA_SERVER_TOKEN;

const WANTED: &str = "/api/v1/data-server/wanted-blobs";
const HEADER: &str = "sunnycloud-rotated-token";

fn empty_page() -> Result<WantedPage, CopySourceError> {
    Ok(WantedPage {
        items: Vec::new(),
        next: None,
    })
}

#[tokio::test]
async fn a_rotated_token_goes_out_in_the_header_of_the_request_that_minted_it_and_in_no_other_answer()
 {
    // Arrange
    let stack = Stack::start().await;
    for _ in 0..2 {
        stack.script.push("CopySource::wanted", empty_page());
    }

    // Act
    let minted = stack
        .as_token(ROTATING_TOKEN, "GET", WANTED, &[], b"")
        .await;
    let ordinary = stack.as_data_server("GET", WANTED, &[], b"").await;

    // Assert
    assert_eq!(minted.status, 200);
    assert_eq!(minted.header(HEADER), Some(ROTATED_TOKEN));
    assert!(!String::from_utf8_lossy(&minted.body).contains(ROTATED_TOKEN));
    assert_eq!(ordinary.status, 200);
    assert_eq!(ordinary.header(HEADER), None);
    stack.stop().await;
}

#[tokio::test]
async fn the_rotated_token_goes_out_also_with_a_failed_or_refused_answer() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "CopySource::wanted",
        Err::<WantedPage, _>(CopySourceError::Unexpected(Box::new(
            std::io::Error::other("down"),
        ))),
    );

    // Act
    let failed = stack
        .as_token(ROTATING_TOKEN, "GET", WANTED, &[], b"")
        .await;
    let bad_query = stack
        .as_token(
            ROTATING_TOKEN,
            "GET",
            &format!("{WANTED}?limit=x"),
            &[],
            b"",
        )
        .await;

    // Assert
    assert_eq!(failed.status, 500);
    assert_eq!(failed.header(HEADER), Some(ROTATED_TOKEN));
    assert_eq!(bad_query.status, 400);
    assert_eq!(bad_query.header(HEADER), Some(ROTATED_TOKEN));
    stack.stop().await;
}

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl LineSink for Lines {
    fn write_line(&self, line: &str) -> std::io::Result<()> {
        self.0
            .lock()
            .expect("the sink is not poisoned")
            .push(line.to_owned());
        Ok(())
    }
}

#[tokio::test]
async fn neither_the_rotated_nor_the_presented_token_reaches_a_log_line() {
    // Arrange
    let lines = Arc::new(Lines::default());
    let (logger, _stats) = subscriber(
        LogConfig {
            format: LogFormat::Json,
            level: Level::INFO,
            component: Component::Api,
        },
        Arc::new(SystemClock::new()),
        lines.clone(),
    );
    // A second registered dispatcher makes tracing ask each thread's own default (see `metrics_log.rs`).
    let _anchor = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
    let _logging = tracing::subscriber::set_default(logger);
    let stack = Stack::start().await;
    stack.script.push("CopySource::wanted", empty_page());
    stack.script.push(
        "CopySource::wanted",
        Err::<WantedPage, _>(CopySourceError::Unexpected(Box::new(
            std::io::Error::other("down"),
        ))),
    );

    // Act
    stack
        .as_token(ROTATING_TOKEN, "GET", WANTED, &[], b"")
        .await;
    stack
        .as_token(ROTATING_TOKEN, "GET", WANTED, &[], b"")
        .await;
    stack.as_data_server("GET", WANTED, &[], b"").await;
    stack.stop().await;

    // Assert
    let logged = lines.0.lock().expect("the sink is not poisoned").join("\n");
    assert!(!logged.is_empty(), "the requests were logged");
    for secret in [ROTATED_TOKEN, ROTATING_TOKEN, DATA_SERVER_TOKEN] {
        assert!(!logged.contains(secret), "{secret} reached the log");
    }
    assert!(logged.contains("request"), "{logged}");
    let _ = DATA_SERVER_ID;
}

#[tokio::test]
async fn every_answer_of_a_data_server_route_carries_the_standard_date_header() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push("CopySource::wanted", empty_page());

    // Act
    let served = stack.as_data_server("GET", WANTED, &[], b"").await;
    let refused = stack.call("GET", WANTED, &[], b"").await;

    // Assert
    for reply in [&served, &refused] {
        let date = reply.header("date").expect("a Date header");
        assert!(is_imf_fixdate(date), "{date}");
    }
    stack.stop().await;
}

/// `Sun, 06 Nov 1994 08:49:37 GMT`: RFC 9110 IMF-fixdate.
fn is_imf_fixdate(text: &str) -> bool {
    let shape = text.len() == 29
        && text.ends_with(" GMT")
        && text.as_bytes()[3] == b','
        && text.as_bytes()[16] == b' '
        && text.as_bytes()[19] == b':'
        && text.as_bytes()[22] == b':';
    shape && text[17..19].bytes().all(|b| b.is_ascii_digit())
}
