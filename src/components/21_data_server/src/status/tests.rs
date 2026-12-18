use std::time::Duration;

use contracts::{AlarmCode, VolumeUsage};
use sc_clock::Timestamp;
use uuid::Uuid;

use super::*;

const START: Timestamp = Timestamp::from_unix_micros(1_800_000_000_000_000);
const HOUR: Duration = Duration::from_secs(3_600);

/// Sets one condition on healthy inputs at a time.
type Raise = Box<dyn Fn(&mut StatusInputs, Timestamp)>;

fn at(hours: u64) -> Timestamp {
    START
        .checked_add(HOUR * u32::try_from(hours).expect("hours"))
        .expect("time")
}

fn book() -> StatusBook {
    StatusBook::new(Uuid::from_u128(7), StatusSettings::default(), START)
}

/// Everything in order: caught up, nothing missing, contact a minute ago.
fn healthy(now: Timestamp) -> StatusInputs {
    StatusInputs {
        tally: Some(CopyTally {
            as_of: Some(now),
            ..CopyTally::default()
        }),
        lag: Some(LagState::CaughtUp),
        space: Some(VolumeUsage {
            held_bytes: 500,
            free_bytes: 10_000,
        }),
        space_limit: Some(1_000),
        last_contact: now.checked_sub(Duration::from_secs(60)),
        release: "1.4.0".to_owned(),
        ..StatusInputs::default()
    }
}

fn codes(status: &CopyStatusItem) -> Vec<AlarmCode> {
    status.alarms.iter().map(|alarm| alarm.code).collect()
}

#[test]
fn healthy_inputs_give_the_figures_and_no_alarm() {
    // Arrange
    let book = book();
    let mut inputs = healthy(at(1));
    inputs.tally = Some(CopyTally {
        files_missing: 3,
        bytes_missing: 300,
        waiting_for_key: 2,
        oldest_missing: Some(at(0)),
        as_of: Some(at(0)),
    });

    // Act
    let status = book.evaluate(at(1), &inputs);

    // Assert
    assert_eq!(status.data_server_id, Uuid::from_u128(7));
    assert_eq!(
        (
            status.files_missing,
            status.bytes_missing,
            status.waiting_for_key
        ),
        (Some(3), Some(300), Some(2))
    );
    assert_eq!(
        (status.space_used, status.space_limit),
        (Some(500), Some(1_000))
    );
    assert_eq!(status.database_lag_seconds, Some(0));
    assert_eq!(status.as_of, Some(at(0)), "dated by the tally's pass");
    assert!(status.alarms.is_empty(), "{:?}", status.alarms);
}

/// AC-3: each condition raises its alarm with a start time, keeps that time while it lasts, and clears when it ends.
#[test]
fn each_condition_raises_its_alarm_and_clears_when_it_ends() {
    let cases: Vec<(AlarmCode, Raise)> = vec![
        (
            AlarmCode::CopyBehind,
            Box::new(|inputs, now| {
                inputs.tally = Some(CopyTally {
                    files_missing: 4,
                    oldest_missing: now.checked_sub(25 * HOUR),
                    ..CopyTally::default()
                })
            }),
        ),
        (
            AlarmCode::DatabaseBehind,
            Box::new(|inputs, _| {
                inputs.lag = Some(LagState::Behind {
                    last_caught_up: None,
                    for_how_long: Duration::from_secs(120),
                    alarm: true,
                })
            }),
        ),
        (
            AlarmCode::MassDeleteFreeze,
            Box::new(|inputs, _| {
                inputs.freeze = Some(MassDeleteStop {
                    started_at: at(1),
                    count: 900,
                })
            }),
        ),
        (
            AlarmCode::SpaceFull,
            Box::new(|inputs, _| inputs.space_full = true),
        ),
        (
            AlarmCode::DamagedCopy,
            Box::new(|inputs, _| inputs.unrepaired = Some(2)),
        ),
        (
            AlarmCode::ClockSkew,
            Box::new(|inputs, _| inputs.clock_skew = true),
        ),
        (
            AlarmCode::DatedCopyFailed,
            Box::new(|inputs, _| inputs.dated_copy_failed = true),
        ),
        (
            AlarmCode::KeyBundleRejected,
            Box::new(|inputs, _| inputs.key_bundle_rejected = true),
        ),
        (
            AlarmCode::NoContact,
            Box::new(|inputs, now| inputs.last_contact = now.checked_sub(HOUR)),
        ),
    ];
    for (code, raise) in cases {
        // Arrange
        let book = book();
        let mut on = healthy(at(2));
        raise(&mut on, at(2));
        let mut still_on = healthy(at(3));
        raise(&mut still_on, at(3));

        // Act
        let first = book.evaluate(at(2), &on);
        let later = book.evaluate(at(3), &still_on);
        let cleared = book.evaluate(at(4), &healthy(at(4)));

        // Assert
        assert_eq!(codes(&first), [code], "{code:?}");
        let expected_since = if code == AlarmCode::MassDeleteFreeze {
            at(1)
        } else {
            at(2)
        };
        assert_eq!(
            later.alarms[0].since, expected_since,
            "{code:?} keeps its start"
        );
        assert!(cleared.alarms.is_empty(), "{code:?} clears");
    }
}

#[test]
fn counts_name_how_many_things_an_alarm_is_about() {
    // Arrange
    let book = book();
    let mut inputs = healthy(at(30));
    inputs.tally = Some(CopyTally {
        files_missing: 4,
        oldest_missing: Some(at(0)),
        ..CopyTally::default()
    });
    inputs.unrepaired = Some(2);
    inputs.freeze = Some(MassDeleteStop {
        started_at: at(29),
        count: 900,
    });

    // Act
    let status = book.evaluate(at(30), &inputs);

    // Assert
    let counts: Vec<(AlarmCode, u64)> = status
        .alarms
        .iter()
        .map(|alarm| (alarm.code, alarm.count))
        .collect();
    assert_eq!(
        counts,
        [
            (AlarmCode::CopyBehind, 4),
            (AlarmCode::MassDeleteFreeze, 900),
            (AlarmCode::DamagedCopy, 2)
        ]
    );
}

/// AC-4: files under a key not held yet are a count, never an alarm; the count clears when the key arrives.
#[test]
fn waiting_for_key_is_a_count_never_an_alarm() {
    // Arrange
    let book = book();
    let mut waiting = healthy(at(48));
    waiting.tally = Some(CopyTally {
        waiting_for_key: 12,
        ..CopyTally::default()
    });

    // Act
    let while_waiting = book.evaluate(at(48), &waiting);
    let key_arrived = book.evaluate(at(49), &healthy(at(49)));

    // Assert
    assert_eq!(while_waiting.waiting_for_key, Some(12));
    assert_eq!(while_waiting.files_missing, Some(0));
    assert!(while_waiting.alarms.is_empty());
    assert_eq!(key_arrived.waiting_for_key, Some(0));
}

#[test]
fn no_contact_since_start_alarms_only_after_the_limit() {
    // Arrange
    let book = book();
    let mut never = healthy(START);
    never.last_contact = None;

    // Act
    let early = book.evaluate(
        START.checked_add(Duration::from_secs(60)).expect("time"),
        &never,
    );
    let late = book.evaluate(at(1), &never);

    // Assert
    assert!(early.alarms.is_empty());
    assert_eq!(codes(&late), [AlarmCode::NoContact]);
}

/// AC-8, AC-9.
#[test]
fn the_check_in_says_all_well_only_without_alarms_and_with_a_status() {
    // Arrange
    let book = book();
    let quiet = book.evaluate(at(1), &healthy(at(1)));
    let mut two = healthy(at(30));
    two.space_full = true;
    two.unrepaired = Some(3);
    let alarmed = book.evaluate(at(30), &two);

    // Act
    let messages = [
        CheckInMessage::from_status(Some(&quiet)),
        CheckInMessage::from_status(Some(&alarmed)),
        CheckInMessage::from_status(None),
    ];

    // Assert
    assert_eq!(
        messages,
        [
            CheckInMessage::AllWell,
            CheckInMessage::Failure("space_full 1\ndamaged_copy 3".to_owned()),
            CheckInMessage::Failure("status_unknown 1".to_owned()),
        ]
    );
}

/// AC-8 on the main server: every data server's alarms, counts added per code.
#[test]
fn the_main_check_in_adds_up_the_alarms_of_every_data_server() {
    // Arrange
    let book = book();
    let quiet = book.evaluate(at(1), &healthy(at(1)));
    let mut damaged = healthy(at(30));
    damaged.unrepaired = Some(3);
    let first = book.evaluate(at(30), &damaged);
    let mut more = healthy(at(30));
    more.unrepaired = Some(2);
    more.space_full = true;
    let second = book.evaluate(at(30), &more);

    // Act
    let messages = [
        CheckInMessage::from_site(Some(&[])),
        CheckInMessage::from_site(Some(&[quiet])),
        CheckInMessage::from_site(Some(&[first, second])),
        CheckInMessage::from_site(None),
    ];

    // Assert
    assert_eq!(
        messages,
        [
            CheckInMessage::AllWell,
            CheckInMessage::AllWell,
            CheckInMessage::Failure("damaged_copy 5\nspace_full 1".to_owned()),
            CheckInMessage::Failure("status_unknown 1".to_owned()),
        ]
    );
}

#[test]
fn every_alarm_name_reads_back() {
    for code in AlarmCode::ALL {
        assert_eq!(AlarmCode::from_name(code.name()), Some(code));
    }
}
