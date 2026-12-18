use std::sync::Arc;

use contracts::CheckInOutcome;
use sc_clock::{ManualClock, Timestamp};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::*;

const START: Timestamp = Timestamp::from_unix_micros(1_800_000_000_000_000);

/// A loopback check-in service answering every call with `status`; each call's request line and body arrive on the
/// channel.
async fn service(status: u16) -> (String, mpsc::UnboundedReceiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!(
        "http://{}/ping/abc",
        listener.local_addr().expect("address")
    );
    let (calls, received) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                let read = socket.read(&mut buffer).await.expect("read");
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request).into_owned();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(str::to_owned)
                        })
                        .and_then(|length| length.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length || read == 0 {
                        let line = text.lines().next().unwrap_or_default().to_owned();
                        calls
                            .send((line, text[end + 4..].to_owned()))
                            .expect("the test listens");
                        break;
                    }
                }
                if read == 0 {
                    break;
                }
            }
            let answer =
                format!("HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            socket.write_all(answer.as_bytes()).await.expect("answer");
        }
    });
    (address, received)
}

fn clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(START))
}

/// AC-8: "all well" to the address, a failure to `<address>/fail` with codes and counts.
#[tokio::test]
async fn all_well_and_failures_reach_their_own_urls() {
    // Arrange
    let (address, mut calls) = service(200).await;
    let check_in = CheckIn::new(Some(&address), clock()).expect("check-in");

    // Act
    let well = check_in.send(&CheckInMessage::AllWell).await;
    let failed = check_in
        .send(&CheckInMessage::Failure(
            "space_full 1\ndamaged_copy 3".to_owned(),
        ))
        .await;

    // Assert
    assert_eq!((well, failed), (CheckInOutcome::Sent, CheckInOutcome::Sent));
    assert_eq!(
        calls.recv().await.expect("first"),
        ("POST /ping/abc HTTP/1.1".to_owned(), String::new())
    );
    assert_eq!(
        calls.recv().await.expect("second"),
        (
            "POST /ping/abc/fail HTTP/1.1".to_owned(),
            "space_full 1\ndamaged_copy 3".to_owned()
        )
    );
    assert_eq!(check_in.last_success(), Some(START));
}

/// AC-10.
#[tokio::test]
async fn no_address_sends_nothing() {
    // Arrange
    let unset = CheckIn::new(None, clock()).expect("unset");
    let blank = CheckIn::new(Some("  "), clock()).expect("blank");

    // Act
    let outcomes = [
        unset.send(&CheckInMessage::AllWell).await,
        blank.send(&CheckInMessage::AllWell).await,
    ];

    // Assert
    assert_eq!(
        outcomes,
        [CheckInOutcome::NotConfigured, CheckInOutcome::NotConfigured]
    );
    assert_eq!(unset.last_success(), None);
}

/// AC-11: a refused or unreachable call fails, keeps the last success, and the next call is made as usual.
#[tokio::test]
async fn a_failed_call_keeps_the_last_success_and_the_next_call_is_made() {
    // Arrange
    let clock = clock();
    let (good, _calls) = service(200).await;
    let (refusing, mut refused_calls) = service(503).await;
    let check_in = CheckIn::new(Some(&good), clock.clone()).expect("good");
    check_in.send(&CheckInMessage::AllWell).await;
    let unreachable = {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("address").port();
        drop(listener);
        CheckIn::new(
            Some(&format!("http://127.0.0.1:{port}/ping")),
            clock.clone(),
        )
        .expect("unreachable")
    };
    let refused = CheckIn::new(Some(&refusing), clock.clone()).expect("refusing");

    // Act
    clock.tick(Duration::from_secs(60));
    let down = unreachable.send(&CheckInMessage::AllWell).await;
    let first = refused.send(&CheckInMessage::AllWell).await;
    let next = refused.send(&CheckInMessage::AllWell).await;

    // Assert
    assert_eq!(
        (down, first, next),
        (
            CheckInOutcome::Failed,
            CheckInOutcome::Failed,
            CheckInOutcome::Failed
        )
    );
    assert!(
        refused_calls.recv().await.is_some() && refused_calls.recv().await.is_some(),
        "both calls made"
    );
    assert_eq!(check_in.last_success(), Some(START));
    assert_eq!(refused.last_success(), None);
}

#[test]
fn only_https_or_loopback_http_is_taken() {
    // Act
    let plain = CheckIn::new(Some("http://hc.example.com/ping/abc"), clock());
    let ftp = CheckIn::new(Some("ftp://hc.example.com/x"), clock());
    let https = CheckIn::new(Some("https://hc.example.com/ping/abc"), clock());

    // Assert
    assert!(matches!(plain, Err(CheckInSetupError::PlainHttp)));
    assert!(matches!(ftp, Err(CheckInSetupError::Invalid)));
    assert!(https.is_ok());
}

#[test]
fn the_fail_url_keeps_the_query() {
    // Arrange
    let address = Url::parse("https://hc.example.com/ping/abc/?rid=1").expect("url");

    // Act
    let fail = fail_url(&address);

    // Assert
    assert_eq!(fail.as_str(), "https://hc.example.com/ping/abc/fail?rid=1");
}
