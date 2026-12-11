use super::*;
use crate::model::rules::{Draft, Msg};

const TEXT: &str = "*.log\nbuild/\n[\n!keep.log\n/x\na/**/b?";

fn with_rules(rules: &str) -> Model {
    let pairs = vec![pair(1, PairState::Active, rules)];
    window(DaemonStatus {
        pairs,
        ..signed_in()
    })
}

fn act(model: &mut Model, msg: Msg) -> Vec<Effect> {
    model.update(super::Msg::Rules(msg))
}

fn draft(model: &Model) -> &Draft {
    model.rules.draft().expect("a draft")
}

/// The field with [`TEXT`], whose line 3 the daemon refused.
fn refused_at_3() -> Model {
    let mut model = with_rules("");
    act(&mut model, Msg::Edited(TEXT.to_owned()));
    act(&mut model, Msg::Save);
    act(
        &mut model,
        Msg::Saved(PairId(1), refused(ControlError::RulesInvalid { line: 3 })),
    );
    model
}

#[test]
fn only_the_line_the_daemon_names_is_marked() {
    let model = refused_at_3();

    let draft = draft(&model);
    assert_eq!(draft.marked, Some(3));
    let error = draft.error.as_ref().expect("a message");
    assert_eq!(error.text, "Line 3 is not a valid pattern.");
    assert_eq!(draft.text, TEXT);
}

#[test]
fn nothing_is_saved_until_the_marked_line_is_changed() {
    // Arrange
    let mut model = refused_at_3();

    // Act and assert
    let other = TEXT.replace("build/", "dist/");
    act(&mut model, Msg::Edited(other.clone()));
    assert!(!draft(&model).can_save());
    assert!(act(&mut model, Msg::Save).is_empty());
    let fixed = other.replace("[", "[ab]");
    act(&mut model, Msg::Edited(fixed.clone()));
    assert_eq!(draft(&model).error, None);
    assert_eq!(
        act(&mut model, Msg::Save),
        [Effect::SetRules(PairId(1), fixed)]
    );
}

#[test]
fn the_mark_follows_its_line_when_lines_come_and_go_around_it() {
    for (text, marked) in [
        (format!("new\n{TEXT}"), Some(4)),
        (TEXT.replace("*.log\n", ""), Some(2)),
        (TEXT.replace("/x\n", ""), Some(3)),
        (TEXT.replace("[\n", ""), None),
        (String::new(), None),
    ] {
        // Arrange
        let mut model = refused_at_3();

        // Act
        act(&mut model, Msg::Edited(text.clone()));

        // Assert
        assert_eq!(draft(&model).marked, marked, "{text:?}");
        let named = draft(&model).error.as_ref().map(|error| error.text.clone());
        assert_eq!(
            named,
            marked.map(|line| format!("Line {line} is not a valid pattern."))
        );
    }
}

#[test]
fn the_last_line_can_be_marked_and_one_beyond_the_text_cannot() {
    for (line, marked) in [(1, Some(1)), (6, Some(6)), (7, None), (0, None)] {
        // Arrange
        let mut model = with_rules("");
        act(&mut model, Msg::Edited(TEXT.to_owned()));
        act(&mut model, Msg::Save);

        // Act
        act(
            &mut model,
            Msg::Saved(PairId(1), refused(ControlError::RulesInvalid { line })),
        );

        // Assert
        assert_eq!(draft(&model).marked, marked, "line {line}");
        assert!(draft(&model).error.is_some());
        assert_eq!(draft(&model).can_save(), marked.is_none());
    }
}

#[test]
fn the_text_is_sent_byte_for_byte() {
    // Arrange
    let mut model = with_rules("");
    let text = "Звіти/\r\n*.日本\n\n  # x \n";
    act(&mut model, Msg::Edited(text.to_owned()));

    // Act
    let calls = act(&mut model, Msg::Save);

    // Assert
    assert_eq!(calls, [Effect::SetRules(PairId(1), text.to_owned())]);
}

#[test]
fn a_save_without_an_answer_keeps_the_text_and_is_not_called_applied() {
    // Arrange
    let mut model = with_rules("a");
    act(&mut model, Msg::Edited("b".to_owned()));
    act(&mut model, Msg::Save);

    // Act
    act(&mut model, Msg::Saved(PairId(1), Err(ClientError::Timeout)));

    // Assert
    assert_eq!(draft(&model).text, "b");
    assert!(draft(&model).error.is_some());
    assert!(draft(&model).can_save());
    assert_eq!(model.rules.applied, 0);
}

#[test]
fn rules_changed_elsewhere_come_into_the_field_but_never_over_the_users_text() {
    // Arrange
    let mut model = with_rules("a");
    let pairs = vec![pair(1, PairState::Active, "from elsewhere")];
    let newer = DaemonStatus {
        pairs,
        ..signed_in()
    };

    // Act and assert
    model.update(super::Msg::Status(Ok(newer.clone())));
    assert_eq!(draft(&model).text, "from elsewhere");
    let mut edited = with_rules("a");
    act(&mut edited, Msg::Edited("mine".to_owned()));
    edited.update(super::Msg::Status(Ok(newer)));
    assert_eq!(draft(&edited).text, "mine");
    assert!(draft(&edited).can_save());
}

#[test]
fn each_pair_keeps_its_own_text() {
    // Arrange
    let pairs = vec![
        pair(1, PairState::Active, "one"),
        pair(2, PairState::Active, "two"),
    ];
    let mut model = window(DaemonStatus {
        pairs,
        ..signed_in()
    });
    act(&mut model, Msg::Edited("one changed".to_owned()));

    // Act
    act(&mut model, Msg::Select(1));

    // Assert
    assert_eq!(draft(&model).text, "two");
    assert!(
        act(&mut model, Msg::Save).is_empty(),
        "nothing was changed here"
    );
    act(&mut model, Msg::Select(0));
    assert_eq!(draft(&model).text, "one changed");
}
