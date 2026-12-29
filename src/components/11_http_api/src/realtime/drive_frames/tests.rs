use std::time::Duration;

use contracts::{DriveImportProgress, DriveRunFailure, DriveRunState, DriveSkippedFile};
use packbin::{Value, unpack};
use uuid::Uuid;

use super::*;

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

fn run_id() -> Uuid {
    let bytes: Vec<u8> = (0x60..0x70).collect();
    Uuid::from_slice(&bytes).expect("16 bytes")
}

/// The two rows of the vector file (its header names them).
fn rows() -> [(&'static str, DriveImportProgress); 2] {
    let running = DriveImportProgress {
        account: Uuid::from_u128(1),
        run: run_id(),
        state: DriveRunState::Running,
        failure: None,
        files_total: 10,
        files_done: 4,
        bytes_total: 10_000,
        bytes_done: 4_000,
        free_bytes: Some(1_200_000_000_000),
        time_left: Some(Duration::from_millis(61_200)),
        skipped: 2,
        first_skipped: vec![
            DriveSkippedFile {
                path: "Forms/Survey".to_owned(),
                reason: "a Google Form cannot be exported".to_owned(),
            },
            DriveSkippedFile {
                path: "Звіт.pdf".to_owned(),
                reason: "a shortcut".to_owned(),
            },
        ],
    };
    let failed = DriveImportProgress {
        state: DriveRunState::Failed,
        failure: Some(DriveRunFailure::ReconnectNeeded),
        time_left: None,
        skipped: 0,
        first_skipped: Vec::new(),
        ..running.clone()
    };
    [
        ("drive_import_running", running),
        ("drive_import_failed_reconnect", failed),
    ]
}

#[test]
fn each_row_of_the_vector_file_packs_to_its_bytes() {
    // Arrange
    let rows = rows();

    // Act
    let packed: Vec<_> = rows
        .iter()
        .map(|(name, row)| (*name, encode_drive_import(row).ok()))
        .collect();

    // Assert
    for (name, bytes) in packed {
        assert_eq!(bytes, Some(vector(name)), "{name}");
    }
}

#[test]
fn the_bytes_of_a_running_import_unpack_to_every_field_with_the_time_left_rounded_up_and_the_free_space()
 {
    // Arrange
    let bytes = vector("drive_import_running");

    // Act
    let values = SCHEME
        .with(|scheme| unpack(scheme, &bytes))
        .expect("unpacks");

    // Assert
    let field = |name: &str| values.get(name).cloned().flatten();
    let texts = |items: &[&str]| {
        let items = items.iter().map(|text| Value::Str((*text).to_owned()));
        Some(Value::List(items.collect()))
    };
    assert_eq!(
        field("run_id"),
        Some(Value::Bytes(run_id().as_bytes().to_vec()))
    );
    assert_eq!(
        (field("state"), field("failure")),
        (Some(Value::U8(2)), Some(Value::U8(0)))
    );
    assert_eq!(
        [
            field("files_total"),
            field("files_done"),
            field("bytes_total"),
            field("bytes_done"),
            field("skipped")
        ],
        [10, 4, 10_000, 4_000, 2].map(|number| Some(Value::U64(number)))
    );
    assert_eq!(field("skipped_paths"), texts(&["Forms/Survey", "Звіт.pdf"]));
    assert_eq!(
        field("skipped_reasons"),
        texts(&["a Google Form cannot be exported", "a shortcut"])
    );
    // 61.2 s left shows as 62: a copy under way never shows less time than there is.
    assert_eq!(field("time_left_s"), Some(Value::U32(62)));
    assert_eq!(field("free_bytes"), Some(Value::U64(1_200_000_000_000)));
}

#[test]
fn a_failed_import_carries_its_failure_and_no_time_left() {
    // Arrange
    let bytes = vector("drive_import_failed_reconnect");

    // Act
    let values = SCHEME
        .with(|scheme| unpack(scheme, &bytes))
        .expect("unpacks");

    // Assert
    let field = |name: &str| values.get(name).cloned().flatten();
    assert_eq!(
        (field("state"), field("failure")),
        (Some(Value::U8(7)), Some(Value::U8(4)))
    );
    assert_eq!(field("time_left_s"), None);
    assert_eq!(field("skipped_paths"), Some(Value::List(Vec::new())));
}

#[test]
fn every_state_and_failure_has_the_number_of_the_contract() {
    // Arrange
    let states = [
        DriveRunState::Planning,
        DriveRunState::Running,
        DriveRunState::Paused,
        DriveRunState::Syncing,
        DriveRunState::Done,
        DriveRunState::Cancelled,
        DriveRunState::Failed,
    ];
    let failures = [
        None,
        Some(DriveRunFailure::NoSpace { needed: 2, free: 1 }),
        Some(DriveRunFailure::QuotaExceeded),
        Some(DriveRunFailure::StorageFull),
        Some(DriveRunFailure::ReconnectNeeded),
        Some(DriveRunFailure::Disconnected),
        Some(DriveRunFailure::TargetInVault),
        Some(DriveRunFailure::TargetNotAFolder),
        Some(DriveRunFailure::TreeChanged),
        Some(DriveRunFailure::AccountNotActive),
        Some(DriveRunFailure::ListingRefused),
        Some(DriveRunFailure::DriveTooLarge),
    ];

    // Act
    let state_numbers = states.map(state_number);
    let failure_numbers = failures
        .each_ref()
        .map(|failure| failure_number(failure.as_ref()));

    // Assert
    assert_eq!(state_numbers, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(failure_numbers, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
}

#[test]
fn only_an_announcement_about_the_sockets_own_account_becomes_its_frame() {
    // Arrange
    let [(_, running), _] = rows();
    let other = Uuid::from_u128(2);

    // Act
    let own = drive_import_frame(running.account, &running).ok().flatten();
    let others = drive_import_frame(other, &running).ok().flatten();

    // Assert
    assert_eq!(own, Some(vector("drive_import_running")));
    assert_eq!(others, None);
}
