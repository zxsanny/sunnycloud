//! The reading connection over a real WebSocket (AZ-4748): frames go both ways unchanged, and it ends when the port says so.

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::client_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error, Message};

use super::support::Stack;
use crate::auth::support::MEMBER_TOKEN;
use crate::harness::EVENT_BOUND;
use crate::harness::storage_machines::{MACHINE_ID, MACHINE_TOKEN, PIECE_REQUEST};

async fn open(
    stack: &Stack,
    token: &str,
) -> Result<tokio_tungstenite::WebSocketStream<TcpStream>, Error> {
    let url = format!(
        "ws://{}/api/v1/storage-machine/reading-channel",
        stack.public
    );
    let mut request = url.into_client_request().expect("a request");
    let bearer = format!("Bearer {token}").parse().expect("a header");
    request.headers_mut().insert("authorization", bearer);
    let stream = TcpStream::connect(stack.public).await.expect("connected");
    client_async(request, stream)
        .await
        .map(|(socket, _)| socket)
}

#[tokio::test]
async fn frames_go_both_ways_and_a_foreign_one_ends_the_connection() {
    // Arrange
    let stack = Stack::start().await;
    let refused = open(&stack, MEMBER_TOKEN).await;
    let mut socket = open(&stack, MACHINE_TOKEN).await.expect("let in");

    // Act
    let asked = tokio::time::timeout(EVENT_BOUND, socket.next())
        .await
        .expect("in time");
    for frame in [&b"answer"[..], b"foreign"] {
        let sent = socket.send(Message::binary(frame.to_vec())).await;
        sent.expect("sent");
    }
    let ended = tokio::time::timeout(EVENT_BOUND, socket.next())
        .await
        .expect("in time");

    // Assert
    assert!(matches!(refused, Err(Error::Http(response)) if response.status() == 403));
    assert_eq!(
        asked.expect("open").expect("a frame"),
        Message::binary(PIECE_REQUEST)
    );
    assert!(!matches!(ended, Some(Ok(Message::Binary(_)))));
    assert_eq!(
        stack.script.log(),
        [
            format!("LentChannels::open ({MACHINE_ID})"),
            "LentChannel::received (6 bytes)".to_owned(),
            "LentChannel::received (7 bytes)".to_owned(),
        ]
    );
    stack.stop().await;
}
