use contracts::{LentSpace, LentTally};

use super::*;
use crate::realtime::frames::{ClientFrame, FrameError, decode_client};

const VECTORS: &str = include_str!("../../../tests/fixtures/realtime_frames.txt");

fn vector(name: &str) -> Vec<u8> {
    let line = VECTORS
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no vector `{name}`"));
    line.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).expect("ascii"), 16).expect("hex"))
        .collect()
}

fn id_of(start: u8) -> Uuid {
    Uuid::from_bytes(std::array::from_fn(|at| {
        start + u8::try_from(at).expect("small")
    }))
}

/// `seconds` after the rows were added.
fn at(seconds: i64) -> Timestamp {
    Timestamp::from_unix_micros(1_765_000_000_000_000 + seconds * 1_000_000)
}

#[test]
fn rows_and_goodbyes_pack_to_the_bytes_the_web_app_reads() {
    // Arrange
    let waiting = StorageMachineView {
        id: id_of(2),
        account_id: id_of(0x40),
        name: "NAS".to_owned(),
        state: StorageMachineState::WaitingForJoin,
        added_at: at(0),
        joined_at: None,
        removed_at: None,
        last_contact_at: None,
        needs_new_join: false,
        space: None,
        copies: LentTally::default(),
    };
    let joined = StorageMachineView {
        id: id_of(1),
        name: "Вітальня".to_owned(),
        state: StorageMachineState::Joined,
        joined_at: Some(at(100)),
        last_contact_at: Some(at(200)),
        space: Some(LentSpace {
            limit: 500_000_000_000,
            used: 400_000,
            free: 499_999_600_000,
        }),
        copies: LentTally {
            files: 3,
            proven_files: 2,
            proven_bytes: 300_000,
            giving_back: 0,
        },
        ..waiting.clone()
    };
    let removed = StorageMachineView {
        id: id_of(3),
        name: "Old".to_owned(),
        state: StorageMachineState::Removed,
        removed_at: Some(at(300)),
        needs_new_join: true,
        copies: LentTally {
            giving_back: 1,
            ..joined.copies
        },
        ..joined.clone()
    };

    // Act
    let packed = [&waiting, &joined, &removed].map(|row| encode_row(row).expect("packs"));
    let gone = encode_gone(id_of(2)).expect("packs");

    // Assert
    assert_eq!(packed[0], vector("storage_machine_row_waiting"));
    assert_eq!(packed[1], vector("storage_machine_row_joined"));
    assert_eq!(packed[2], vector("storage_machine_row_removed"));
    assert_eq!(gone, vector("storage_machine_gone"));
}

#[test]
fn a_watch_names_whose_computers_and_anything_else_is_malformed() {
    // Arrange
    let names = ["own", "all", "stop"].map(|name| format!("watch_storage_machines_{name}"));

    // Act
    let read = names.map(|name| decode_client(&vector(&name)));
    let other = decode_client(&vector("bad_client_watch_storage_machines_value"));

    // Assert
    let frame = |whose| Ok(ClientFrame::WatchStorageMachines { whose });
    assert_eq!(
        read,
        [
            frame(Some(Whose::Own)),
            frame(Some(Whose::Everybody)),
            frame(None)
        ]
    );
    assert!(matches!(other, Err(FrameError::Malformed(_))), "{other:?}");
}
