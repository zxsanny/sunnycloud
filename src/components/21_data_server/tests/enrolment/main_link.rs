//! The data server's end of the link (AZ-4521): the token that works is sent, a refused current token is retried once
//! with the previous one, a rotated token is kept and the previous dropped once the new one is accepted (AZ-4511
//! AC-4), a streamed body is never sent twice, and the main server's clock is read from its answers.

use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use bytes::Bytes;
use contracts::Enrolled;
use sc_clock::{ManualClock, Timestamp};
use sunnycloud_data_server::{CopyLink, DataServerCredentials, LinkError, MainClockSkew, MainLink};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::enrolment::support::{DataServer, Env};

/// One request as the stub saw it.
#[derive(Debug, Clone)]
struct Seen {
    line: String,
    token: String,
}

type Answer = Arc<dyn Fn(&Seen) -> (u16, Vec<(String, String)>, String) + Send + Sync>;

/// A loopback main server answering with `answer`; every request is recorded.
async fn stub(answer: Answer) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let (answer, record) = (answer.clone(), record.clone());
            tokio::spawn(async move {
                let (read, mut write) = socket.into_split();
                let mut read = BufReader::new(read);
                loop {
                    let mut line = String::new();
                    if read.read_line(&mut line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let (mut token, mut length, mut chunked) = (String::new(), 0_usize, false);
                    loop {
                        let mut header = String::new();
                        read.read_line(&mut header).await.expect("header");
                        let header = header.trim_end().to_owned();
                        if header.is_empty() {
                            break;
                        }
                        let lower = header.to_ascii_lowercase();
                        if let Some(value) = lower.strip_prefix("authorization: bearer ") {
                            token = header[header.len() - value.len()..].to_owned();
                        } else if let Some(value) = lower.strip_prefix("content-length: ") {
                            length = value.trim().parse().expect("length");
                        } else if lower == "transfer-encoding: chunked" {
                            chunked = true;
                        }
                    }
                    if chunked {
                        loop {
                            let mut size = String::new();
                            read.read_line(&mut size).await.expect("chunk size");
                            let size = usize::from_str_radix(size.trim(), 16).expect("hex");
                            let mut chunk = vec![0_u8; size + 2];
                            read.read_exact(&mut chunk).await.expect("chunk");
                            if size == 0 {
                                break;
                            }
                        }
                    } else {
                        let mut body = vec![0_u8; length];
                        read.read_exact(&mut body).await.expect("body");
                    }
                    let request = Seen {
                        line: line.trim_end().to_owned(),
                        token,
                    };
                    record.lock().expect("record").push(request.clone());
                    let (status, headers, body) = answer(&request);
                    let mut text =
                        format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\n", body.len());
                    for (name, value) in headers {
                        text.push_str(&format!("{name}: {value}\r\n"));
                    }
                    text.push_str("\r\n");
                    text.push_str(&body);
                    write.write_all(text.as_bytes()).await.expect("answer");
                }
            });
        }
    });
    (address, seen)
}

const BUNDLE: &str = r#"{"version": 3, "sealed": "AAEC"}"#;

async fn enrolled(env: &Env, token: &str) -> Arc<DataServerCredentials> {
    let server = DataServer::new(env, "ds");
    let folder = env.scratch.join("ds").join("credentials");
    let credentials = Arc::new(DataServerCredentials::new(
        folder,
        Arc::new(server.keyring(env)),
    ));
    credentials.make_key_pair().await.expect("key pair");
    credentials
        .keep_enrolment(&Enrolled {
            id: Uuid::new_v4(),
            token: sunnycloud_data_server::presented(token.to_owned()),
        })
        .await
        .expect("keep");
    credentials
}

async fn tokens(credentials: &DataServerCredentials) -> Vec<String> {
    let (_, tokens) = credentials
        .enrolment()
        .await
        .expect("read")
        .expect("enrolled");
    tokens
        .iter()
        .map(|token| token.expose().to_owned())
        .collect()
}

fn clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(Timestamp::from_unix_micros(
        1_800_000_000_000_000,
    )))
}

#[tokio::test]
async fn a_rotated_token_is_kept_the_previous_is_retried_once_and_dropped_after_the_new_one_works()
{
    // Arrange
    let env = Env::new().await;
    let credentials = enrolled(&env, "sc_dsv_old").await;
    let accept_new = Arc::new(Mutex::new(false));
    let accept = accept_new.clone();
    let (address, seen) = stub(Arc::new(move |request: &Seen| {
        let new_works = *accept.lock().expect("flag");
        match request.token.as_str() {
            "sc_dsv_old" if !new_works => (
                200,
                vec![(
                    "sunnycloud-rotated-token".to_owned(),
                    "sc_dsv_new".to_owned(),
                )],
                BUNDLE.to_owned(),
            ),
            "sc_dsv_new" if new_works => (200, Vec::new(), BUNDLE.to_owned()),
            "sc_dsv_old" => (200, Vec::new(), BUNDLE.to_owned()),
            _ => (401, Vec::new(), String::new()),
        }
    }))
    .await;
    let link = MainLink::new(&address, credentials.clone(), clock()).expect("link");

    // Act
    let rotated = link.key_bundle().await.expect("first call");
    let after_rotation = tokens(&credentials).await;
    let retried = link.key_bundle().await.expect("new refused, old retried");
    *accept_new.lock().expect("flag") = true;
    let accepted = link.key_bundle().await.expect("new accepted");
    let after_acceptance = tokens(&credentials).await;

    // Assert
    assert_eq!(
        (rotated.version, retried.version, accepted.version),
        (3, 3, 3)
    );
    assert_eq!(after_rotation, ["sc_dsv_new", "sc_dsv_old"]);
    assert_eq!(after_acceptance, ["sc_dsv_new"]);
    let offered: Vec<String> = seen
        .lock()
        .expect("seen")
        .iter()
        .map(|r| r.token.clone())
        .collect();
    assert_eq!(
        offered,
        ["sc_dsv_old", "sc_dsv_new", "sc_dsv_old", "sc_dsv_new"]
    );
    drop((link, credentials));
    env.finish().await;
}

#[tokio::test]
async fn a_streamed_piece_is_sent_once_and_a_refusal_is_the_credential_refused() {
    // Arrange
    let env = Env::new().await;
    let credentials = enrolled(&env, "sc_dsv_old").await;
    credentials
        .keep_rotated(&sunnycloud_data_server::presented("sc_dsv_new".to_owned()))
        .await
        .expect("rotated");
    let (address, seen) = stub(Arc::new(|_: &Seen| (403, Vec::new(), String::new()))).await;
    let link = MainLink::new(&address, credentials.clone(), clock()).expect("link");
    let body: contracts::ByteStream = Box::pin(futures_util::stream::iter([Ok(
        Bytes::from_static(b"piece"),
    )]));

    // Act
    let offered = link.offer_repair_piece(Uuid::new_v4(), 5, 0, body).await;
    drop(link);

    // Assert
    assert!(matches!(offered, Err(LinkError::Refused)), "{offered:?}");
    let seen = seen.lock().expect("seen").clone();
    assert_eq!(seen.len(), 1, "the body is not sent twice");
    assert!(
        seen[0]
            .line
            .starts_with("PUT /api/v1/data-server/repair-offers/")
            && seen[0].line.contains("/pieces/0?stored_len=5 "),
        "{}",
        seen[0].line
    );
    assert_eq!(seen[0].token, "sc_dsv_new", "the current token");
    drop(credentials);
    env.finish().await;
}

#[tokio::test]
async fn the_main_servers_clock_is_read_from_its_answers() {
    // Arrange
    let env = Env::new().await;
    let credentials = enrolled(&env, "sc_dsv_old").await;
    let clock = clock();
    let main_time = UNIX_EPOCH + Duration::from_secs(1_800_000_000 + 90);
    let date = httpdate::fmt_http_date(main_time);
    let (address, _seen) = stub(Arc::new(move |_: &Seen| {
        (
            200,
            vec![("date".to_owned(), date.clone())],
            BUNDLE.to_owned(),
        )
    }))
    .await;
    let link = MainLink::new(&address, credentials.clone(), clock.clone()).expect("link");

    // Act
    let before = link.skew().await;
    link.key_bundle().await.expect("call");
    let after = link.skew().await;

    // Assert
    assert_eq!(before, None);
    assert_eq!(after, Some(Duration::from_secs(90)));
    assert_eq!(
        link.last_contact(),
        Some(Timestamp::from_unix_micros(1_800_000_000_000_000))
    );
    drop((link, credentials));
    env.finish().await;
}
