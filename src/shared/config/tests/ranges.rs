//! AZ-4424: the worker timer keys that the supervisor adds to a clock reading have bounded ranges.
//! AZ-4439: the decoder limit keys (cpu, memory, output) have a floor of 1 in every environment.

mod common;

use std::time::{Duration, Instant};

use common::*;
use sc_config::{ConfigSources, Environment, Reader, Reason, TABLE};

/// `(key, min, max)` of the keys the watchdog adds to an `Instant`, in the readers that bind them.
const TIMERS: [(&str, &str, &str); 4] = [
    ("decoder_silence_timeout", "100ms", "1h"),
    ("decoder_cancel_grace", "100ms", "1h"),
    ("photo_job_timeout", "1s", "7d"),
    ("video_job_timeout", "1s", "7d"),
];

fn readers_of(key: &str) -> Vec<Reader> {
    let spec = TABLE.iter().find(|spec| spec.key == key).expect(key);
    READERS
        .into_iter()
        .filter(|reader| spec.read_by.contains(*reader))
        .collect()
}

fn production_sources(reader: Reader, key: &str, value: &str) -> ConfigSources {
    sources_in(Environment::Production, reader, key, value)
}

fn sources_in(environment: Environment, reader: Reader, key: &str, value: &str) -> ConfigSources {
    let mut sources = valid_sources(reader);
    set_key(&mut sources, "environment", environment.as_str());
    set_key(&mut sources, key, value);
    sources
}

#[test]
fn each_timer_key_has_its_documented_range_in_the_table() {
    // Arrange
    let table_range = |key: &str| {
        TABLE
            .iter()
            .find(|spec| spec.key == key)
            .and_then(|s| s.range)
    };

    // Act
    let ranges = TIMERS.map(|(key, _, _)| table_range(key));

    // Assert
    for ((key, min, max), range) in TIMERS.iter().zip(ranges) {
        assert_eq!(range, Some((*min, *max)), "{key}");
    }
}

#[test]
fn a_timer_of_ten_billion_billion_seconds_refuses_the_start_naming_the_key() {
    for (key, min, max) in TIMERS {
        for reader in readers_of(key) {
            // Arrange
            let sources = production_sources(reader, key, "10000000000000000000s");

            // Act
            let result = load_reader(reader, &sources);

            // Assert
            assert_eq!(
                problems_of(result),
                vec![problem(
                    key,
                    Reason::OutOfRange {
                        min: min.into(),
                        max: max.into()
                    }
                )],
                "{key} {reader:?}"
            );
        }
    }
}

#[test]
fn az4431_an_absurd_timer_is_refused_by_the_same_error_in_every_environment() {
    for (key, min, max) in TIMERS {
        for reader in readers_of(key) {
            for environment in [
                Environment::Production,
                Environment::Test,
                Environment::Development,
            ] {
                // Arrange
                let sources = sources_in(environment, reader, key, "10000000000000000000s");

                // Act
                let result = load_reader(reader, &sources);

                // Assert
                assert_eq!(
                    problems_of(result),
                    vec![problem(
                        key,
                        Reason::OutOfRange {
                            min: min.into(),
                            max: max.into()
                        }
                    )],
                    "{key} {reader:?} {environment:?}"
                );
            }
        }
    }
}

#[test]
fn the_refusal_text_names_the_key_and_the_range() {
    // Arrange
    let sources = production_sources(
        Reader::Worker,
        "decoder_cancel_grace",
        "10000000000000000000s",
    );

    // Act
    let text = load_reader(Reader::Worker, &sources)
        .unwrap_err()
        .to_string();

    // Assert
    assert!(text.contains("decoder_cancel_grace"), "{text}");
    assert!(text.contains("100ms to 1h"), "{text}");
}

#[test]
fn a_timer_just_inside_the_ceiling_is_accepted_and_one_millisecond_above_is_refused() {
    for (key, _, max) in TIMERS {
        let spec = TABLE.iter().find(|spec| spec.key == key).expect(key);
        let (_, ceiling) = spec.duration_range().expect(key);
        let above = format!("{}ms", ceiling.as_millis() + 1);
        for reader in readers_of(key) {
            // Arrange
            let at_max = production_sources(reader, key, max);
            let over = production_sources(reader, key, &above);

            // Act
            let accepted = load_reader(reader, &at_max);
            let refused = load_reader(reader, &over);

            // Assert
            assert!(accepted.is_ok(), "{key} = {max} {reader:?}");
            assert_eq!(problems_of(refused).len(), 1, "{key} = {above} {reader:?}");
        }
    }
}

#[test]
fn the_h2_and_default_values_stay_valid_in_production() {
    let values = [
        ("decoder_silence_timeout", "1s"),
        ("decoder_cancel_grace", "500ms"),
        ("decoder_cancel_grace", "400ms"),
        ("photo_job_timeout", "2s"),
        ("photo_job_timeout", "5s"),
        ("video_job_timeout", "60s"),
    ];
    for (key, value) in values {
        for reader in readers_of(key) {
            // Arrange
            let sources = production_sources(reader, key, value);

            // Act
            let result = load_reader(reader, &sources);

            // Assert
            assert!(result.is_ok(), "{key} = {value} {reader:?}: {result:?}");
        }
    }
}

#[test]
fn the_widest_sums_of_the_ceilings_fit_the_clock_with_a_year_to_spare() {
    // Arrange
    let ceiling = |key: &str| {
        let spec = TABLE.iter().find(|spec| spec.key == key).expect(key);
        spec.duration_range().expect(key).1
    };
    let job = ceiling("photo_job_timeout").max(ceiling("video_job_timeout"));
    let grace = ceiling("decoder_cancel_grace");
    let silence = ceiling("decoder_silence_timeout");

    // Act
    let wall_trip = job + grace;
    let widest = wall_trip + grace + silence;

    // Assert
    assert!(widest < Duration::from_secs(8 * 24 * 3600), "{widest:?}");
    assert!(Instant::now().checked_add(widest).is_some());
}

/// `(key, min, max)` of the decoder limit keys that a zero value would make unusable.
const LIMITS: [(&str, &str, &str); 6] = [
    ("photo_cpu", "1", "1024"),
    ("photo_memory", "1B", "1TiB"),
    ("video_cpu", "1", "1024"),
    ("video_memory", "1B", "1TiB"),
    ("decoder_max_output_photo", "1B", "1TiB"),
    ("decoder_max_output_video", "1B", "1TiB"),
];

#[test]
fn az4439_a_zero_decoder_limit_is_refused_naming_the_key_in_every_environment() {
    for (key, min, max) in LIMITS {
        for reader in readers_of(key) {
            for environment in [
                Environment::Production,
                Environment::Test,
                Environment::Development,
            ] {
                // Arrange
                let sources = sources_in(environment, reader, key, "0");

                // Act
                let result = load_reader(reader, &sources);

                // Assert
                assert_eq!(
                    problems_of(result),
                    vec![problem(
                        key,
                        Reason::OutOfRange {
                            min: min.into(),
                            max: max.into()
                        }
                    )],
                    "{key} {reader:?} {environment:?}"
                );
            }
        }
    }
}

#[test]
fn az4439_each_decoder_limit_has_its_documented_range_and_its_ends_are_accepted() {
    for (key, min, max) in LIMITS {
        let spec = TABLE.iter().find(|spec| spec.key == key).expect(key);
        assert_eq!(spec.range, Some((min, max)), "{key}");
        for reader in readers_of(key) {
            for value in [min, max] {
                // Arrange
                let sources = sources_in(Environment::Development, reader, key, value);

                // Act
                let result = load_reader(reader, &sources);

                // Assert
                assert!(result.is_ok(), "{key} = {value} {reader:?}: {result:?}");
            }
        }
    }
}
