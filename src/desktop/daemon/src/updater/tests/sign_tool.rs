//! The library half of `update-sign`: arguments and the CI guard.

use std::ffi::OsString;

use crate::updater::Slot;
use crate::updater::sign::{SignArgs, SignError, parse_args, refuse_on_ci};

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn parse_args_reads_the_three_options() {
    // Act
    let parsed = parse_args(args(&[
        "--slot",
        "recovery",
        "--manifest",
        "m.json",
        "--key",
        "k",
    ]));

    // Assert
    assert_eq!(
        parsed.expect("parsed"),
        SignArgs {
            manifest: "m.json".into(),
            key: "k".into(),
            slot: Slot::Recovery
        }
    );
}

#[test]
fn parse_args_refuses_anything_else() {
    // Arrange
    let refused = [
        args(&["--manifest", "m.json", "--slot", "active"]),
        args(&["--manifest", "m.json", "--key", "k", "--slot", "backup"]),
        args(&[
            "--manifest",
            "m.json",
            "--key",
            "k",
            "--key",
            "k2",
            "--slot",
            "active",
        ]),
        args(&[
            "--manifest",
            "m.json",
            "--key-hex",
            "00",
            "--slot",
            "active",
        ]),
        args(&["--manifest", "m.json", "--slot", "active", "--key"]),
    ];

    for list in refused {
        // Act
        let outcome = parse_args(list.clone());

        // Assert
        assert!(
            matches!(outcome, Err(SignError::Usage(_))),
            "{list:?}: {outcome:?}"
        );
    }
}

#[test]
fn refuse_on_ci_refuses_when_ci_or_github_actions_is_set() {
    // Arrange
    let only = |set: &'static str| move |name: &str| (name == set).then(|| OsString::from(""));

    // Act
    let outcomes = (
        refuse_on_ci(only("CI")),
        refuse_on_ci(only("GITHUB_ACTIONS")),
        refuse_on_ci(only("HOME")),
    );

    // Assert
    assert!(matches!(outcomes.0, Err(SignError::OnCi("CI"))));
    assert!(matches!(outcomes.1, Err(SignError::OnCi("GITHUB_ACTIONS"))));
    assert!(outcomes.2.is_ok());
}
