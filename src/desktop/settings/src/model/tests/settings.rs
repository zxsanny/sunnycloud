use ipc_schema::{Settings, SettingsPatch};

use super::*;
use crate::model::settings::{Key, Msg, SettingsTab};

fn values() -> Settings {
    Settings {
        bandwidth_limit: 100,
        hash_throttle: 0.25,
        autostart: false,
        tray: true,
    }
}

fn opened() -> Model {
    let mut model = window(signed_in());
    act(&mut model, Msg::Read(Ok(values())));
    model
}

fn act(model: &mut Model, msg: Msg) -> Vec<Effect> {
    model.update(super::Msg::Settings(msg))
}

fn patch(calls: &[Effect]) -> &SettingsPatch {
    let [Effect::SetSettings(_, patch)] = calls else {
        panic!("not one change: {calls:?}");
    };
    patch
}

#[test]
fn a_change_is_one_call_with_one_key() {
    // Arrange
    let mut model = opened();
    let only = |change: fn(&mut SettingsPatch)| {
        let mut patch = SettingsPatch {
            bandwidth_limit: None,
            hash_throttle: None,
            autostart: None,
            tray: None,
        };
        change(&mut patch);
        patch
    };

    // Act and assert
    let calls = act(&mut model, Msg::ApplyBandwidth(" 5000 ".to_owned()));
    assert_eq!(
        patch(&calls),
        &only(|patch| patch.bandwidth_limit = Some(5000))
    );
    let calls = act(&mut model, Msg::Toggle(Key::Autostart, true));
    assert_eq!(patch(&calls), &only(|patch| patch.autostart = Some(true)));
    let calls = act(&mut model, Msg::Toggle(Key::Tray, false));
    assert_eq!(patch(&calls), &only(|patch| patch.tray = Some(false)));
    let calls = act(&mut model, Msg::Toggle(Key::Throttle, false));
    assert_eq!(
        patch(&calls),
        &only(|patch| patch.hash_throttle = Some(1.0))
    );
    let calls = act(&mut model, Msg::Toggle(Key::Throttle, true));
    assert_eq!(
        patch(&calls),
        &only(|patch| patch.hash_throttle = Some(0.25))
    );
}

#[test]
fn the_shown_value_is_the_one_the_daemon_echoes() {
    // Arrange
    let mut model = opened();
    act(&mut model, Msg::ApplyBandwidth("5000".to_owned()));
    assert_eq!(
        model.settings.values,
        Some(values()),
        "nothing is shown before the answer"
    );

    // Act
    let echo = Settings {
        bandwidth_limit: 4096,
        ..values()
    };
    act(&mut model, Msg::Applied(Key::Bandwidth, Ok(echo.clone())));

    // Assert
    assert_eq!(model.settings.values, Some(echo));
    assert_eq!(model.settings.applied.get(&Key::Bandwidth), Some(&1));
}

#[test]
fn a_change_that_was_refused_or_not_answered_goes_back() {
    let invalid = ControlError::SettingInvalid {
        key: "bandwidth_limit".to_owned(),
    };
    for (error, says) in [
        (ClientError::Control(invalid), "not allowed"),
        (ClientError::Timeout, "did not answer within 5 seconds"),
    ] {
        // Arrange
        let mut model = opened();
        act(&mut model, Msg::ApplyBandwidth("5000".to_owned()));
        let before = model.settings.revisions.clone();

        // Act
        let next = act(&mut model, Msg::Applied(Key::Bandwidth, Err(error)));

        // Assert
        assert_eq!(model.settings.values, Some(values()));
        let changed = |key| model.settings.revisions[&key] != before[&key];
        assert!(changed(Key::Bandwidth), "the control is set again");
        assert!(!changed(Key::Autostart), "the others are left alone");
        let error = &model.settings.errors[&Key::Bandwidth].text;
        assert!(
            error.starts_with("The bandwidth limit") && error.contains(says),
            "{error}"
        );
        assert_eq!(model.settings.applied.get(&Key::Bandwidth), None);
        assert_eq!(next, [Effect::GetSettings], "a late success shows up");
    }
}

#[test]
fn a_limit_that_is_no_number_is_not_sent() {
    for text in ["", "-1", "2.5", "fast"] {
        // Arrange
        let mut model = opened();

        // Act
        let calls = act(&mut model, Msg::ApplyBandwidth(text.to_owned()));

        // Assert
        assert!(calls.is_empty(), "{text:?}");
        assert!(model.settings.errors.contains_key(&Key::Bandwidth));
    }
}

#[test]
fn any_share_below_a_whole_core_is_shown_as_going_easy() {
    for (share, easy) in [(0.0, true), (0.25, true), (0.5, true), (1.0, false)] {
        let values = Settings {
            hash_throttle: share,
            ..values()
        };

        assert_eq!(SettingsTab::throttled(&values), easy, "{share}");
    }
}
