use ipc_schema::HoldDecision;

use super::{Fixture, fixture};
use crate::delete_guard::{DeleteBatch, GuardError, HeldDeletes, Resolution, Verdict};
use crate::local_index::PairState;

/// 200 local deletes (a directory) and 3 remote deletes: the pair is held with both directions in the detail.
fn held_pair(f: &Fixture) -> HeldDeletes {
    f.add_files("album", 200);
    f.add_files("notes", 3);
    let remote = vec![
        "notes/f1".to_owned(),
        "notes/f2".to_owned(),
        "notes/f3".to_owned(),
    ];
    let local = vec!["album".to_owned()];
    let verdict = f
        .guard
        .evaluate(
            f.pair_id,
            &DeleteBatch {
                local: &local,
                remote: &remote,
            },
        )
        .expect("evaluate");
    assert!(matches!(verdict, Verdict::Hold(_)));
    HeldDeletes { local, remote }
}

#[test]
fn confirming_releases_exactly_the_held_deletes_and_the_pair_is_active_when_the_hold_ends() {
    // Arrange
    let f = fixture();
    let held = held_pair(&f);

    // Act
    let resolution = f.guard.resolve(f.pair_id, HoldDecision::ConfirmDeletes);
    let state = f.state();
    let ended = f.guard.end_hold(f.pair_id);

    // Assert
    assert_eq!(resolution.expect("resolve"), Resolution::Release(held));
    assert_eq!(state, PairState::HoldMassDelete);
    assert!(ended.is_ok(), "{ended:?}");
    assert_eq!(f.state(), PairState::Active);
    let pair = f.index.get_pair(f.pair_id).expect("read").expect("pair");
    assert_eq!(pair.hold_detail, None);
}

#[test]
fn restoring_hands_exactly_the_held_paths_to_the_applier_and_releases_none() {
    // Arrange
    let f = fixture();
    let held = held_pair(&f);

    // Act
    let resolution = f.guard.resolve(f.pair_id, HoldDecision::RestoreFromServer);

    // Assert
    assert_eq!(resolution.expect("resolve"), Resolution::Restore(held));
    assert_eq!(f.state(), PairState::HoldMassDelete);
}

#[test]
fn resolving_a_pair_without_a_hold_is_no_such_hold() {
    // Arrange
    let f = fixture();

    // Act
    let confirm = f.guard.resolve(f.pair_id, HoldDecision::ConfirmDeletes);
    let restore = f.guard.resolve(f.pair_id, HoldDecision::RestoreFromServer);

    // Assert
    assert!(matches!(confirm, Err(GuardError::NoSuchHold)));
    assert!(matches!(restore, Err(GuardError::NoSuchHold)));
}

#[test]
fn a_hold_is_resolved_once() {
    // Arrange
    let f = fixture();
    held_pair(&f);
    f.guard.end_hold(f.pair_id).expect("first end");

    // Act
    let second = f.guard.resolve(f.pair_id, HoldDecision::ConfirmDeletes);
    let ended = f.guard.end_hold(f.pair_id);

    // Assert
    assert!(matches!(second, Err(GuardError::NoSuchHold)));
    assert!(matches!(ended, Err(GuardError::NoSuchHold)));
}

#[test]
fn a_missing_root_hold_has_no_decision() {
    // Arrange
    let f = fixture();
    f.index
        .set_pair_state(f.pair_id, PairState::RootMissing, None)
        .expect("hold");

    // Act
    let resolution = f.guard.resolve(f.pair_id, HoldDecision::ConfirmDeletes);
    let ended = f.guard.end_hold(f.pair_id);

    // Assert
    assert!(matches!(resolution, Err(GuardError::RootHold)));
    assert!(matches!(ended, Err(GuardError::RootHold)));
    assert_eq!(f.state(), PairState::RootMissing);
}

#[test]
fn after_resolving_the_next_small_batch_passes_and_a_large_one_holds_again() {
    // Arrange
    let f = fixture();
    held_pair(&f);
    f.guard.end_hold(f.pair_id).expect("ended");
    let small = vec!["notes/f1".to_owned()];
    let large = vec!["album".to_owned()];

    // Act
    let first = f.guard.evaluate(
        f.pair_id,
        &DeleteBatch {
            local: &small,
            remote: &[],
        },
    );
    let second = f.guard.evaluate(
        f.pair_id,
        &DeleteBatch {
            local: &large,
            remote: &[],
        },
    );

    // Assert
    assert_eq!(first.expect("small"), Verdict::Release);
    assert!(matches!(second.expect("large"), Verdict::Hold(_)));
}

#[test]
fn a_pause_takes_the_place_of_a_hold_and_a_resume_never_ends_one() {
    // Arrange
    let f = fixture();
    held_pair(&f);

    // Act
    f.guard.resume(f.pair_id).expect("resume");
    let still_held = f.state();
    f.guard.pause(f.pair_id).expect("pause");
    let paused = f.state();
    f.guard.resume(f.pair_id).expect("resume");

    // Assert
    assert_eq!(still_held, PairState::HoldMassDelete);
    assert_eq!(paused, PairState::Paused);
    assert_eq!(f.state(), PairState::Active);
}
