use contracts::{DataServerState, DataServerView};
use packbin::Value;
use sc_clock::Timestamp;
use uuid::Uuid;

use super::*;
use crate::realtime::frames::{ClientFrame, FrameError, decode_client};

const VECTORS: &str = include_str!("../../../tests/fixtures/realtime_frames.txt");

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_hexdigit).collect();
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).expect("ascii"), 16).expect("hex"))
        .collect()
}

fn vector(name: &str) -> Vec<u8> {
    let line = VECTORS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no vector `{name}`"));
    hex(line)
}

fn id_of(start: u8) -> Uuid {
    let bytes: Vec<u8> = (0..16).map(|offset| start.wrapping_add(offset)).collect();
    Uuid::from_slice(&bytes).expect("16 bytes")
}

const ADDED: i64 = 1_765_000_000_000_000;

fn at(micros: i64) -> Timestamp {
    Timestamp::from_unix_micros(micros)
}

/// The three rows of the vector file (its header names them).
fn rows() -> [(&'static str, DataServerView); 3] {
    let waiting = DataServerView {
        id: id_of(0x02),
        name: "Backup".to_owned(),
        state: DataServerState::WaitingForJoin,
        added_at: at(ADDED),
        enrolled_at: None,
        revoked_at: None,
        last_contact_at: None,
        bundle_version: None,
        confirmed_key_ids: vec![],
        needs_new_enrolment: false,
    };
    let active = DataServerView {
        id: id_of(0x01),
        name: "zxstation".to_owned(),
        state: DataServerState::Enrolled,
        enrolled_at: Some(at(ADDED + 100_000_000)),
        last_contact_at: Some(at(ADDED + 200_000_000)),
        bundle_version: Some(3),
        confirmed_key_ids: vec![1, 2],
        ..waiting.clone()
    };
    let revoked = DataServerView {
        id: id_of(0x03),
        name: "Офіс".to_owned(),
        state: DataServerState::Revoked,
        enrolled_at: Some(at(ADDED + 100_000_000)),
        revoked_at: Some(at(ADDED + 300_000_000)),
        last_contact_at: Some(at(ADDED + 200_000_000)),
        bundle_version: Some(1),
        confirmed_key_ids: vec![1],
        needs_new_enrolment: true,
        ..waiting.clone()
    };
    [
        ("data_server_row_active", active),
        ("data_server_row_waiting", waiting),
        ("data_server_row_revoked_must_enrol", revoked),
    ]
}

#[test]
fn each_row_of_the_vector_file_packs_to_its_bytes() {
    // Arrange
    let rows = rows();

    // Act
    let packed: Vec<_> = rows
        .iter()
        .map(|(name, row)| (*name, encode_data_server_row(row).ok()))
        .collect();

    // Assert
    for (name, bytes) in packed {
        assert_eq!(bytes, Some(vector(name)), "{name}");
    }
}

#[test]
fn the_bytes_of_the_vector_file_unpack_to_every_field_of_the_row() {
    // Arrange
    let bytes = vector("data_server_row_revoked_must_enrol");

    // Act
    let values = SCHEMES
        .with(|schemes| unpack(&schemes.row, &bytes))
        .expect("unpacks");

    // Assert
    let field = |name: &str| values.get(name).cloned().flatten();
    assert_eq!(
        field("id"),
        Some(Value::Bytes(id_of(0x03).as_bytes().to_vec()))
    );
    assert_eq!(field("state"), Some(Value::U8(3)));
    assert_eq!(field("name"), Some(Value::Str("Офіс".to_owned())));
    assert_eq!(
        field("confirmed_key_ids"),
        Some(Value::List(vec![Value::U16(1)]))
    );
    assert_eq!(field("revoked_at"), Some(Value::U64(1_765_000_300_000_000)));
    assert_eq!(field("bundle_version"), Some(Value::U64(1)));
    assert_eq!(field("needs_new_enrolment"), Some(Value::U8(1)));
}

#[test]
fn a_waiting_row_carries_no_optional_field() {
    // Arrange
    let bytes = vector("data_server_row_waiting");

    // Act
    let values = SCHEMES
        .with(|schemes| unpack(&schemes.row, &bytes))
        .expect("unpacks");

    // Assert
    for name in [
        "enrolled_at",
        "revoked_at",
        "last_contact_at",
        "bundle_version",
        "needs_new_enrolment",
    ] {
        assert_eq!(values.get(name).cloned().flatten(), None, "{name}");
    }
}

#[test]
fn watch_frames_of_the_vector_file_start_and_stop() {
    // Arrange
    let (start, stop) = (
        vector("watch_data_servers_start"),
        vector("watch_data_servers_stop"),
    );

    // Act
    let read = (decode_client(&start), decode_client(&stop));

    // Assert
    assert_eq!(read.0, Ok(ClientFrame::WatchDataServers { watch: true }));
    assert_eq!(read.1, Ok(ClientFrame::WatchDataServers { watch: false }));
}

#[test]
fn a_watch_value_other_than_0_or_1_is_malformed() {
    // Arrange
    let bytes = vector("bad_client_watch_data_servers_value");

    // Act
    let read = decode_client(&bytes);

    // Assert
    assert!(matches!(read, Err(FrameError::Malformed(_))), "{read:?}");
}

#[test]
fn a_row_sent_by_a_client_is_a_server_only_type() {
    // Arrange
    let bytes = vector("data_server_row_waiting");

    // Act
    let read = decode_client(&bytes);

    // Assert
    assert_eq!(read, Err(FrameError::ServerOnlyType(DATA_SERVER_ROW)));
}

#[test]
fn the_rest_of_the_admin_client_block_is_still_unknown() {
    // Arrange
    let bytes = [0x62, 0x01];

    // Act
    let read = decode_client(&bytes);

    // Assert
    assert_eq!(read, Err(FrameError::UnknownType(0x62)));
}

#[test]
fn a_negative_key_id_is_refused_rather_than_wrapped() {
    // Arrange
    let (_, mut row) = rows()[0].clone();
    row.confirmed_key_ids = vec![-1];

    // Act
    let packed = encode_data_server_row(&row);

    // Assert
    assert!(
        matches!(packed, Err(RowError::OutOfRange("confirmed_key_ids"))),
        "{packed:?}"
    );
}
