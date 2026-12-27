use crate::common;

use std::collections::HashSet;

use common::valid;
use sc_clock::Timestamp;
use sc_names::{NameKey, conflict_copy_name, name_key, validate_name, validate_stored_name};

// 2026-11-05 14:30:59 UTC
const AT: Timestamp = Timestamp::from_unix_micros(1_793_889_059_000_000);

fn copy(name: &str, label: &str) -> String {
    conflict_copy_name(&valid(name), AT, label, 1).into_string()
}

#[test]
fn format_is_stem_conflict_copy_utc_minute_device_extension() {
    assert_eq!(
        copy("report.docx", "laptop"),
        "report (conflict copy 2026-11-05 14-30 laptop).docx"
    );
}

#[test]
fn extension_is_text_from_the_last_dot_when_there_is_a_stem() {
    assert_eq!(
        copy("a.tar.gz", "d"),
        "a.tar (conflict copy 2026-11-05 14-30 d).gz"
    );
    assert_eq!(
        copy("noext", "d"),
        "noext (conflict copy 2026-11-05 14-30 d)"
    );
    assert_eq!(
        copy(".bashrc", "d"),
        ".bashrc (conflict copy 2026-11-05 14-30 d)"
    );
    assert_eq!(copy("a.", "d"), "a (conflict copy 2026-11-05 14-30 d).");
    assert_eq!(
        copy("\u{e9}.t\u{e9}xt", "d"),
        "\u{e9} (conflict copy 2026-11-05 14-30 d).t\u{e9}xt"
    );
}

#[test]
fn time_is_utc_and_floored_to_the_minute() {
    let at = |micros| {
        conflict_copy_name(&valid("f"), Timestamp::from_unix_micros(micros), "", 1).into_string()
    };
    assert_eq!(at(0), "f (conflict copy 1970-01-01 00-00)");
    assert_eq!(at(59_999_999), "f (conflict copy 1970-01-01 00-00)");
    assert_eq!(at(60_000_000), "f (conflict copy 1970-01-01 00-01)");
    assert_eq!(at(-1), "f (conflict copy 1969-12-31 23-59)");
    assert_eq!(
        at(951_782_400_000_000),
        "f (conflict copy 2000-02-29 00-00)"
    );
}

#[test]
fn label_is_sanitised_with_underscores() {
    let label = "my/laptop\0\u{7}\u{202e}\u{61c}\u{2069}\u{85}v1.2";
    assert_eq!(
        copy("a.txt", label),
        "a (conflict copy 2026-11-05 14-30 my_laptop______v1_2).txt"
    );
}

#[test]
fn empty_label_drops_the_label_part() {
    assert_eq!(copy("a.txt", ""), "a (conflict copy 2026-11-05 14-30).txt");
}

#[test]
fn long_multibyte_stem_and_long_label_fit_255_bytes_and_keep_the_extension() {
    let stem = "\u{4e2d}".repeat(83); // 249 bytes
    let name = format!("{stem}.txt");
    assert!(
        validate_name(&name).is_ok(),
        "the contested name is a legal 253-byte name"
    );
    let label = format!(
        "{}/\u{202e}{}",
        "d\u{e9}vice".repeat(30),
        "\u{1f600}".repeat(20)
    );
    let got = copy(&name, &label);
    assert!(got.len() <= 255, "{} bytes", got.len());
    assert!(got.ends_with(").txt"));
    assert!(got.contains("(conflict copy 2026-11-05 14-30"));
    assert!(!got.contains('/') && !got.contains('\u{202e}'));
    assert!(validate_name(&got).is_ok());
    assert!(
        got.starts_with(&"\u{4e2d}".repeat(10)),
        "the stem is kept before the label is cut"
    );
}

#[test]
fn label_is_cut_before_the_stem() {
    let name = format!("{}.txt", "a".repeat(100));
    let got = copy(&name, &"L".repeat(300));
    assert_eq!(got.len(), 255);
    assert!(
        got.starts_with(&format!("{} (conflict copy", "a".repeat(100))),
        "full stem kept"
    );
    assert!(got.ends_with("L).txt"));

    let long_stem = format!("{}.txt", "a".repeat(250));
    let got = copy(&long_stem, "device");
    assert!(got.len() <= 255);
    assert!(
        !got.contains("device"),
        "label dropped before the stem is cut: {got}"
    );
    assert!(got.ends_with("14-30).txt"));
    assert!(got.starts_with(&"a".repeat(150)));
}

#[test]
fn truncation_never_splits_a_character() {
    for extra in 0..4 {
        let name = format!("{}{}.txt", "a".repeat(extra), "\u{1f600}".repeat(60));
        let got = copy(&name, "x");
        assert!(got.len() <= 255);
        assert!(validate_name(&got).is_ok());
    }
}

#[test]
fn oversized_extension_is_part_of_the_stem() {
    let name = format!("a.{}", "x".repeat(200));
    let got = copy(&name, "d");
    assert!(got.len() <= 255);
    assert!(!got.ends_with(&"x".repeat(65)));
    assert!(got.contains("(conflict copy"));
    assert!(validate_name(&got).is_ok());

    let at_cap = format!("a.{}", "x".repeat(sc_names::MAX_EXTENSION_BYTES - 1));
    assert!(copy(&at_cap, "d").ends_with(&format!("d).{}", "x".repeat(63))));
}

#[test]
fn a_number_from_two_on_goes_before_the_extension() {
    let numbered =
        |number| conflict_copy_name(&valid("report.docx"), AT, "laptop", number).into_string();
    assert_eq!(
        numbered(2),
        "report (conflict copy 2026-11-05 14-30 laptop) (2).docx"
    );
    assert_eq!(
        numbered(4096),
        "report (conflict copy 2026-11-05 14-30 laptop) (4096).docx"
    );
}

#[test]
fn numbered_names_fit_255_bytes_and_differ_also_when_the_stem_is_cut() {
    let name = valid(&format!("{}.txt", "\u{4e2d}".repeat(80)));
    let mut keys: HashSet<NameKey> = HashSet::new();
    for number in (1..=120).chain([u64::MAX]) {
        let got = conflict_copy_name(&name, AT, &"d".repeat(300), number);
        assert!(got.as_str().len() <= 255, "number {number}");
        assert!(got.as_str().ends_with(".txt"));
        assert!(
            keys.insert(name_key(&got)),
            "number {number} has its own name"
        );
    }
}

/// The vault's encrypted names are 216 or 1,444 characters without a dot (`sc_names.md`, Conflict copy): cutting one would make
/// it unreadable for good.
#[test]
fn an_encrypted_name_survives_copies_of_copies() {
    // Arrange
    let (short, long_form) = ("Ab_-5678".repeat(27), "Ab_-".repeat(361));
    let long = "v1.2 ".repeat(60);

    for name in [&short, &long_form] {
        for label in ["", "laptop", "v1.2", ".", &long] {
            for number in [1, 2, 999] {
                let mut copy = validate_stored_name(name).expect("a stored name");
                for _ in 0..5 {
                    // Act
                    copy = conflict_copy_name(&copy, AT, label, number);

                    // Assert
                    assert!(copy.as_str().starts_with(name), "{label:?}: {copy}");
                    assert!(validate_stored_name(copy.as_str()).is_ok(), "{copy}");
                }
            }
        }
    }
}
