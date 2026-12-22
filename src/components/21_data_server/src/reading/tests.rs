//! The hub against a computer that does not keep to the rules.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use contracts::LentChannels as _;
use uuid::Uuid;

use super::hub::LentReadingHub;
use contracts::LentReadError;

/// An answer frame: the request's id, a kind, bytes.
fn answer(request: &Bytes, kind: u8, bytes: &[u8]) -> Bytes {
    [&request[..4], &[kind], bytes].concat().into()
}

#[tokio::test(start_paused = true)]
async fn a_silent_computer_fails_a_read_after_ten_seconds_and_is_disconnected() {
    // Arrange
    let hub = Arc::new(LentReadingHub::default());
    let machine = Uuid::new_v4();
    let mut channel = hub.open(machine);
    let began = tokio::time::Instant::now();

    // Act
    let silent = hub.read(machine, Uuid::new_v4(), 0, 10).await;
    let waited = began.elapsed();
    let asked = channel.next().await;
    let ended = channel.next().await;
    let next = hub.read(machine, Uuid::new_v4(), 0, 10).await;

    // Assert
    assert!(matches!(silent, Err(LentReadError::Unreachable)));
    assert_eq!(waited.as_secs(), 10);
    assert!(asked.is_some());
    assert!(ended.is_none());
    assert!(matches!(next, Err(LentReadError::Unreachable)));
}

#[tokio::test(start_paused = true)]
async fn a_computer_that_drips_ends_the_read_all_the_same() {
    // Arrange: a byte every nine seconds, never silent for ten.
    let hub = Arc::new(LentReadingHub::default());
    let machine = Uuid::new_v4();
    let mut channel = hub.open(machine);
    let began = tokio::time::Instant::now();
    let reading = {
        let hub = Arc::clone(&hub);
        tokio::spawn(async move { hub.read(machine, Uuid::nil(), 0, 128 << 10).await })
    };
    let request = channel.next().await.expect("a request");

    // Act
    while !reading.is_finished() && began.elapsed() < Duration::from_secs(600) {
        channel
            .received(answer(&request, 0, b"x"))
            .expect("asked for");
        tokio::time::sleep(Duration::from_secs(9)).await;
    }

    // Assert
    let read = reading.await.expect("ran");
    assert!(matches!(read, Err(LentReadError::Unreachable)));
    assert!(began.elapsed() < Duration::from_secs(20));
}

#[tokio::test]
async fn an_answer_nobody_waits_for_is_dropped_and_one_nobody_asked_for_is_refused() {
    // Arrange
    let hub = Arc::new(LentReadingHub::default());
    let machine = Uuid::new_v4();
    let mut channel = hub.open(machine);
    let read = |len: u32| {
        let hub = Arc::clone(&hub);
        tokio::spawn(async move { hub.read(machine, Uuid::nil(), 0, len).await })
    };
    let given_up = read(4);
    let first = channel.next().await.expect("a request");
    given_up.abort();
    assert!(given_up.await.is_err());

    // Act
    let late = [
        channel.received(answer(&first, 0, b"ab")),
        channel.received(answer(&first, 0, b"cd")),
    ];
    let after_its_end = channel.received(answer(&first, 0, b"e"));
    let waiting = read(4);
    let second = channel.next().await.expect("a request");
    let too_long = channel.received(answer(&second, 0, b"abcde"));
    let good = channel.received(answer(&second, 0, b"abcd"));
    let bytes = waiting.await.expect("ran");
    let malformed = [
        channel.received(Bytes::new()),
        channel.received(answer(&second, 0, b"")),
        channel.received(answer(&second, 7, b"x")),
    ];

    // Assert
    assert!(late.iter().all(Result::is_ok));
    assert!(after_its_end.is_err() && too_long.is_err());
    assert!(good.is_ok());
    assert_eq!(bytes.expect("answered"), b"abcd"[..]);
    assert!(malformed.iter().all(Result::is_err));
}

#[tokio::test]
async fn a_second_connection_of_a_computer_ends_the_first_and_never_more_than_eight_requests_are_open()
 {
    // Arrange
    let hub = Arc::new(LentReadingHub::default());
    let machine = Uuid::new_v4();
    let mut old = hub.open(machine);
    let mut new = hub.open(machine);
    let reads: Vec<_> = (0..9)
        .map(|_| {
            let hub = Arc::clone(&hub);
            tokio::spawn(async move { hub.read(machine, Uuid::nil(), 0, 1).await })
        })
        .collect();

    // Act
    let old_ended = old.next().await;
    drop(old);
    let mut asked = Vec::new();
    for _ in 0..8 {
        asked.push(new.next().await.expect("a request"));
    }
    let ninth = tokio::time::timeout(Duration::from_millis(100), new.next()).await;
    new.received(answer(&asked[0], 0, b"x")).expect("asked for");
    let after_an_answer = new.next().await;
    drop(new);

    // Assert
    assert!(old_ended.is_none());
    assert!(ninth.is_err());
    assert!(after_an_answer.is_some());
    let outcomes = futures_util::future::join_all(reads).await;
    let answered = outcomes
        .into_iter()
        .filter(|read| read.as_ref().is_ok_and(Result::is_ok))
        .count();
    assert_eq!(answered, 1);
}
