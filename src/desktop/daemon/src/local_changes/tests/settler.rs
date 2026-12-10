use std::time::Duration;

use sc_clock::{Clock, ManualClock, Timestamp};

use crate::local_changes::settler::{Observed, Settler};

const MS: Duration = Duration::from_millis(1);

fn file(size: u64) -> Observed {
    Observed::File { size, mtime_ns: 1 }
}

#[test]
fn a_growing_file_is_released_once_after_it_stopped_growing() {
    // Arrange
    let clock = ManualClock::new(Timestamp::from_unix_micros(0));
    let mut settler = Settler::new(400 * MS);
    let mut released = Vec::new();

    // Act
    for ms in (0..=2000u32).step_by(50) {
        let size = u64::from(ms.min(300) / 100);
        if matches!(ms, 0 | 100 | 200 | 300) {
            settler.hint("a.bin".into(), file(size), clock.monotonic());
        }
        for path in settler.due(clock.monotonic()) {
            if settler.confirm(&path, file(size), clock.monotonic()) {
                released.push((ms, path));
            }
        }
        clock.tick(50 * MS);
    }

    // Assert
    assert_eq!(released, [(700, "a.bin".to_owned())]);
    assert_eq!(settler.next_due(), None);
}

#[test]
fn a_change_without_a_hint_is_caught_at_the_last_look_and_a_repeated_hint_delays_nothing() {
    // Arrange
    let clock = ManualClock::new(Timestamp::from_unix_micros(0));
    let mut settler = Settler::new(400 * MS);
    settler.hint("silent".into(), file(1), clock.monotonic());
    settler.hint("same".into(), file(1), clock.monotonic());
    clock.tick(200 * MS);
    settler.hint("same".into(), file(1), clock.monotonic());
    clock.tick(200 * MS);

    // Act
    let due = settler.due(clock.monotonic());
    let silent = settler.confirm("silent", file(2), clock.monotonic());
    let same = settler.confirm("same", file(1), clock.monotonic());
    clock.tick(400 * MS);
    let later = settler.confirm("silent", file(2), clock.monotonic());

    // Assert
    assert_eq!(due, ["same", "silent"]);
    assert!(!silent, "it changed during the wait");
    assert!(same);
    assert!(later);
}
