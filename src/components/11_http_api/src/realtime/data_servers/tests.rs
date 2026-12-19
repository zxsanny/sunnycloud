use contracts::DataServerState;
use sc_clock::Timestamp;

use super::*;

fn row(id: u128, name: &str) -> DataServerView {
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

fn sent(rows: &[DataServerView]) -> HashMap<Uuid, DataServerView> {
    rows.iter().map(|row| (row.id, row.clone())).collect()
}

#[test]
fn after_a_start_every_row_is_changed() {
    // Arrange
    let rows = vec![row(1, "a"), row(2, "b"), row(3, "c")];

    // Act
    let changed = changed(&HashMap::new(), rows.clone());

    // Assert
    assert_eq!(changed, rows);
}

#[test]
fn only_the_row_that_moved_is_changed() {
    // Arrange
    let before = vec![row(1, "a"), row(2, "b"), row(3, "c")];
    let mut now = before.clone();
    now[1].last_contact_at = Some(Timestamp::from_unix_micros(33_000_000));

    // Act
    let changed = changed(&sent(&before), now.clone());

    // Assert
    assert_eq!(changed, vec![now[1].clone()]);
}

#[test]
fn nothing_is_changed_when_nothing_moved() {
    // Arrange
    let rows = vec![row(1, "a"), row(2, "b")];

    // Act
    let changed = changed(&sent(&rows), rows);

    // Assert
    assert_eq!(changed, vec![]);
}

#[test]
fn each_field_the_page_shows_counts_as_a_change() {
    // Arrange
    let before = row(1, "a");
    let variants = [
        DataServerView {
            state: DataServerState::Revoked,
            ..before.clone()
        },
        DataServerView {
            revoked_at: Some(Timestamp::from_unix_micros(9)),
            ..before.clone()
        },
        DataServerView {
            confirmed_key_ids: vec![1, 2],
            ..before.clone()
        },
        DataServerView {
            needs_new_enrolment: true,
            ..before.clone()
        },
        DataServerView {
            bundle_version: Some(2),
            ..before.clone()
        },
        DataServerView {
            name: "renamed".to_owned(),
            ..before.clone()
        },
    ];

    // Act
    let counts: Vec<usize> = variants
        .into_iter()
        .map(|now| changed(&sent(std::slice::from_ref(&before)), vec![now]).len())
        .collect();

    // Assert
    assert_eq!(counts, vec![1; 6]);
}

#[test]
fn a_new_row_is_changed_and_the_known_ones_are_not() {
    // Arrange
    let before = vec![row(1, "a")];
    let now = vec![row(1, "a"), row(2, "new")];

    // Act
    let changed = changed(&sent(&before), now.clone());

    // Assert
    assert_eq!(changed, vec![now[1].clone()]);
}
