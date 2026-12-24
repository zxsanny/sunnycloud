use sunnycloud_http_api::registry::BodyClass;

use super::support::*;

#[tokio::test]
async fn a_chunked_body_is_cut_at_the_limit_and_the_port_is_not_called() {
    // Arrange
    let server = Limited::start().await;
    let mut raw = Raw::connect(server.public.addr).await;
    let chunk = vec![b'a'; 40 * KIB];

    // Act
    raw.send(&Raw::head(
        "POST",
        path_of(BodyClass::Small),
        "transfer-encoding: chunked\r\n",
        "",
    ))
    .await;
    for _ in 0..2 {
        raw.send(format!("{:x}\r\n", chunk.len()).as_bytes()).await;
        raw.send(&chunk).await;
        raw.send(b"\r\n").await;
    }
    raw.send(b"0\r\n\r\n").await;
    let answer = raw.finish(ANSWER_BOUND).await;

    // Assert
    assert_eq!(status_of(&answer), Some(413));
    assert_eq!(body_of(&answer)["code"], "size_too_large");
    assert_eq!(server.port_calls(), 0);
    assert_eq!(server.limit_exceeded().await, 1.0);
    server.stop().await;
}

#[tokio::test]
async fn a_chunked_body_within_the_limit_reaches_the_port() {
    // Arrange
    let server = Limited::start().await;
    let mut raw = Raw::connect(server.public.addr).await;

    // Act
    raw.send(&Raw::head(
        "POST",
        path_of(BodyClass::Small),
        "transfer-encoding: chunked\r\n",
        "",
    ))
    .await;
    raw.send(b"5\r\nhello\r\n0\r\n\r\n").await;
    let answer = raw.finish(ANSWER_BOUND).await;

    // Assert
    assert_eq!(
        status_of(&answer),
        Some(202),
        "the unscripted port answers an error"
    );
    assert_eq!(server.port_calls(), 1);
    server.stop().await;
}

/// Four large finishing requests hold every place without sending their bodies.
#[tokio::test]
async fn a_fifth_large_finishing_request_waits_unread_while_a_small_one_passes() {
    // Arrange
    let server = Limited::start().await;
    let finish = path_of(BodyClass::Finish);
    let head =
        |length: usize| Raw::head("POST", finish, &format!("content-length: {length}\r\n"), "");
    let mut holders = Vec::new();
    for _ in 0..4 {
        let mut raw = Raw::connect(server.public.addr).await;
        raw.send(&head(5 * MIB)).await;
        holders.push(raw);
    }
    tokio::time::sleep(TIMER / 6).await;

    // Act
    let mut small = Raw::connect(server.public.addr).await;
    small.send(&head(MIB)).await;
    small.send(&vec![7u8; MIB]).await;
    let small = status_of(&small.finish(ANSWER_BOUND).await);
    let calls_after_small = server.port_calls();
    let addr = server.public.addr;
    let fifth_head = head(5 * MIB);
    let fifth = tokio::spawn(async move {
        let mut raw = Raw::connect(addr).await;
        raw.send(&fifth_head).await;
        raw.send(&vec![7u8; 5 * MIB]).await;
        status_of(&raw.finish(ANSWER_BOUND).await)
    });
    tokio::time::sleep(TIMER / 6).await;
    let calls_while_full = server.port_calls();
    drop(holders);
    let fifth = fifth.await.expect("fifth request");

    // Assert
    assert_eq!(small, Some(202));
    assert_eq!((calls_after_small, calls_while_full), (1, 1));
    assert_eq!(fifth, Some(202));
    server.stop().await;
}
