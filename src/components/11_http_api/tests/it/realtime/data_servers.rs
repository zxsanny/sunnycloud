//! AZ-4554: an admin's socket follows the data servers (`WatchDataServers` 0x60, `DataServerRow` 0x70). The rows are
//! 21's answer and scripted here; the frame bytes are pinned by the shared vector file (unit tests).

use std::time::Duration;

use contracts::{DataServerState, DataServerView, EnrolmentError, RevalidatorError};
use sc_clock::Timestamp;
use sunnycloud_http_api::RealtimeLimits;
use uuid::Uuid;

use super::support::{Client, Realtime, admin_headers, ping, subscribe};
use crate::harness::Script;

const SESSION: &str = "PrincipalRevalidator::revalidate";
const LIST: &str = "DataServerEnrolment::list";
const ROW: u8 = 0x70;

const WATCH: [u8; 2] = [0x60, 1];
const STOP: [u8; 2] = [0x60, 0];

fn server(id: u128, name: &str) -> DataServerView {
    DataServerView {
        id: Uuid::from_u128(id),
        name: name.to_owned(),
        state: DataServerState::Enrolled,
        added_at: Timestamp::from_unix_micros(1_000_000),
        enrolled_at: Some(Timestamp::from_unix_micros(2_000_000)),
        revoked_at: None,
        last_contact_at: Some(Timestamp::from_unix_micros(3_000_000)),
        bundle_version: Some(1),
        confirmed_key_ids: vec![1],
        needs_new_enrolment: false,
    }
}

/// The session stands and 21 answers `rows`: one look.
fn look(script: &Script, rows: Vec<DataServerView>) {
    script.push(SESSION, Ok::<_, RevalidatorError>(true));
    script.push(LIST, Ok::<_, EnrolmentError>(rows));
}

/// No timed look: a test decides when one happens (a repeated `WatchDataServers 1` looks at once).
fn on_watch_only() -> RealtimeLimits {
    RealtimeLimits {
        data_server_look: Duration::from_secs(600),
        ..RealtimeLimits::default()
    }
}

async fn admin(realtime: &Realtime) -> Client {
    let mut client = Client::open(realtime.addr(), &admin_headers())
        .await
        .expect("the handshake succeeds");
    assert_eq!(client.frame().await[0], 0x20, "Hello");
    client.send(&subscribe(1, 0)).await;
    client
}

async fn member(realtime: &Realtime) -> Client {
    let mut client = realtime.connect().await;
    assert_eq!(client.frame().await[0], 0x20, "Hello");
    client.send(&subscribe(1, 0)).await;
    client
}

/// The data server id of a `DataServerRow`.
fn row_id(frame: &[u8]) -> Uuid {
    assert_eq!(frame[0], ROW, "a data server row");
    Uuid::from_slice(&frame[1..17]).expect("16 id bytes")
}

/// Nothing else was sent before the answer to this ping (one task sends in order).
async fn nothing_before_pong(client: &mut Client, nonce: u32) {
    client.send(&ping(nonce)).await;
    let next = client.frame().await;
    assert_eq!(
        next,
        [&[0x24][..], &nonce.to_le_bytes()].concat(),
        "Pong, no other frame first"
    );
}

#[tokio::test]
async fn an_admin_who_watches_gets_every_row_then_only_the_row_that_changed() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(on_watch_only()).await;
    let mut client = admin(&realtime).await;
    look(
        &realtime.script,
        vec![server(1, "a"), server(2, "b"), server(3, "c")],
    );
    client.send(&WATCH).await;
    let first: Vec<Uuid> = vec![
        row_id(&client.frame().await),
        row_id(&client.frame().await),
        row_id(&client.frame().await),
    ];
    let mut moved = server(2, "b");
    moved.last_contact_at = Some(Timestamp::from_unix_micros(33_000_000));
    look(
        &realtime.script,
        vec![server(1, "a"), moved, server(3, "c")],
    );

    // Act
    client.send(&WATCH).await;

    // Assert
    let expected: Vec<Uuid> = (1..=3).map(Uuid::from_u128).collect();
    assert_eq!(first, expected);
    assert_eq!(row_id(&client.frame().await), Uuid::from_u128(2));
    nothing_before_pong(&mut client, 7).await;
    realtime.stop().await;
}

#[tokio::test]
async fn a_look_with_no_change_sends_nothing() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(on_watch_only()).await;
    let mut client = admin(&realtime).await;
    look(&realtime.script, vec![server(1, "a")]);
    client.send(&WATCH).await;
    row_id(&client.frame().await);
    look(&realtime.script, vec![server(1, "a")]);

    // Act
    client.send(&WATCH).await;

    // Assert
    nothing_before_pong(&mut client, 8).await;
    assert_eq!(realtime.script.calls(LIST), 2);
    realtime.stop().await;
}

#[tokio::test]
async fn a_watch_of_a_user_who_is_not_an_admin_gets_no_row_and_the_socket_stays() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(on_watch_only()).await;
    let mut client = member(&realtime).await;
    realtime
        .script
        .push(SESSION, Ok::<_, RevalidatorError>(true));
    realtime.script.push(
        LIST,
        Err::<Vec<DataServerView>, _>(EnrolmentError::Forbidden),
    );

    // Act
    client.send(&WATCH).await;

    // Assert
    nothing_before_pong(&mut client, 9).await;
    let asked = realtime
        .script
        .log()
        .into_iter()
        .find(|line| line.starts_with(LIST));
    let asked = asked.expect("21 was asked, with the member as the actor");
    assert!(asked.contains("role: User"), "{asked}");
    realtime.stop().await;
}

#[tokio::test]
async fn a_session_that_ended_closes_the_socket_4401_without_a_row() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(on_watch_only()).await;
    let mut client = admin(&realtime).await;
    realtime
        .script
        .push(SESSION, Ok::<_, RevalidatorError>(false));

    // Act
    client.send(&WATCH).await;

    // Assert
    assert_eq!(client.close_code().await, Some(4401));
    assert_eq!(realtime.script.calls(LIST), 0);
    realtime.stop().await;
}

#[tokio::test]
async fn a_failed_read_skips_the_look_and_the_next_one_sends_the_rows() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(on_watch_only()).await;
    let mut client = admin(&realtime).await;
    realtime
        .script
        .push(SESSION, Ok::<_, RevalidatorError>(true));
    realtime.script.push(
        LIST,
        Err::<Vec<DataServerView>, _>(EnrolmentError::Unexpected(Box::new(std::io::Error::other(
            "database unreachable",
        )))),
    );
    client.send(&WATCH).await;
    nothing_before_pong(&mut client, 10).await;
    look(&realtime.script, vec![server(1, "a")]);

    // Act
    client.send(&WATCH).await;

    // Assert
    assert_eq!(row_id(&client.frame().await), Uuid::from_u128(1));
    realtime.stop().await;
}

#[tokio::test]
async fn a_stopped_watch_forgets_what_it_sent_and_a_new_one_sends_every_row_again() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(on_watch_only()).await;
    let mut client = admin(&realtime).await;
    look(&realtime.script, vec![server(1, "a")]);
    client.send(&WATCH).await;
    row_id(&client.frame().await);
    client.send(&STOP).await;
    look(&realtime.script, vec![server(1, "a")]);

    // Act
    client.send(&WATCH).await;

    // Assert
    assert_eq!(row_id(&client.frame().await), Uuid::from_u128(1));
    realtime.stop().await;
}

#[tokio::test]
async fn a_watching_socket_looks_again_by_itself_after_the_look_interval() {
    // Arrange
    let limits = RealtimeLimits {
        data_server_look: Duration::from_millis(200),
        ..RealtimeLimits::default()
    };
    let realtime = Realtime::start_with_data_servers(limits).await;
    let mut client = admin(&realtime).await;
    look(&realtime.script, vec![server(1, "a")]);
    client.send(&WATCH).await;
    row_id(&client.frame().await);
    let mut revoked = server(1, "a");
    revoked.state = DataServerState::Revoked;

    // Act
    look(&realtime.script, vec![revoked]);

    // Assert
    let frame = client.frame().await;
    assert_eq!(row_id(&frame), Uuid::from_u128(1));
    assert_eq!(frame[17], 3, "state revoked");
    realtime.stop().await;
}

#[tokio::test]
async fn a_socket_that_does_not_watch_never_asks_for_data_servers() {
    // Arrange
    let realtime = Realtime::start_with_data_servers(RealtimeLimits {
        data_server_look: Duration::from_millis(50),
        ..RealtimeLimits::default()
    })
    .await;
    let mut client = admin(&realtime).await;

    // Act
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Assert
    nothing_before_pong(&mut client, 11).await;
    assert_eq!(realtime.script.calls(LIST), 0);
    realtime.stop().await;
}
