use ipc_schema::{LoginPrompt, LoginState, LogoutOutcome};

use super::*;
use crate::model::account::{Login, Msg};

fn prompt() -> LoginPrompt {
    LoginPrompt {
        verification_url: "https://cloud.example/device".to_owned(),
        user_code: "WDJB-MJHT".to_owned(),
        expires_at: "2026-12-11T14:37:00Z".to_owned(),
    }
}

fn waiting() -> Model {
    let mut model = window(empty());
    model.update(super::Msg::Account(Msg::LoginState(Ok(
        LoginState::SignedOut,
    ))));
    model.update(super::Msg::Account(Msg::SignIn));
    model.update(super::Msg::Account(Msg::SignInStarted(Ok(prompt()))));
    model
}

fn act(model: &mut Model, msg: Msg) -> Vec<Effect> {
    model.update(super::Msg::Account(msg))
}

#[test]
fn every_error_of_an_address_is_shown_at_the_address() {
    let errors = [
        ControlError::HttpsRequired,
        ControlError::ServerUnreachable,
        ControlError::UpgradeRequired {
            message: "Please update to 1.2".to_owned(),
        },
        ControlError::SignedIn,
    ];
    for error in errors {
        // Arrange
        let mut model = window(empty());
        let name = error.variant_name();

        // Act
        let calls = act(&mut model, Msg::ApplyServer("http://x".to_owned()));
        act(&mut model, Msg::ServerApplied(refused(error)));

        // Assert
        assert_eq!(calls, [Effect::SetServer("http://x".to_owned())]);
        let shown = model.account.server_error.expect("an error at the address");
        assert!(!shown.text.contains(name), "a raw code: {}", shown.text);
        assert_eq!(model.account.login_error, None);
        assert_eq!(model.account.applied, 0);
    }
}

#[test]
fn an_address_that_was_taken_is_applied_once() {
    // Arrange
    let mut model = window(empty());

    // Act
    act(
        &mut model,
        Msg::ApplyServer("https://cloud.example".to_owned()),
    );
    let twice = act(
        &mut model,
        Msg::ApplyServer("https://cloud.example".to_owned()),
    );
    act(&mut model, Msg::ServerApplied(Ok(())));

    // Assert
    assert!(twice.is_empty(), "one call per action");
    assert_eq!(model.account.applied, 1);
}

#[test]
fn a_sign_in_without_a_server_says_so_at_the_button() {
    // Arrange
    let mut model = window(empty());

    // Act
    act(&mut model, Msg::SignIn);
    act(
        &mut model,
        Msg::SignInStarted(refused(ControlError::ServerNotSet)),
    );

    // Assert
    assert!(model.account.login_error.is_some());
    assert_eq!(model.account.server_error, None);
    assert_eq!(model.account.login, Login::SignedOut);
}

#[test]
fn a_sign_in_is_followed_until_the_account_is_there() {
    // Arrange
    let mut model = waiting();

    // Act and assert
    assert_eq!(model.account.login, Login::Waiting(Some(prompt())));
    for _ in 0..3 {
        let next = act(&mut model, Msg::LoginState(Ok(LoginState::Pending)));
        assert_eq!(next, [Effect::LoginStatusLater]);
        assert_eq!(model.account.login, Login::Waiting(Some(prompt())));
    }
    let next = act(&mut model, Msg::LoginState(Ok(LoginState::Approved)));
    assert_eq!(next, [Effect::Status]);
    assert!(model.account.is_signed_in());
    model.update(super::Msg::Status(Ok(signed_in())));
    assert!(model.account.signed_in);
}

#[test]
fn a_denied_or_expired_sign_in_can_be_begun_again() {
    for (state, login) in [
        (LoginState::Denied, Login::Denied),
        (LoginState::Expired, Login::Expired),
    ] {
        // Arrange
        let mut model = waiting();

        // Act
        let next = act(&mut model, Msg::LoginState(Ok(state)));

        // Assert
        assert!(
            next.is_empty(),
            "a finished sign-in is not asked about again"
        );
        assert_eq!(model.account.login, login);
        assert_eq!(act(&mut model, Msg::SignIn), [Effect::LoginStart]);
    }
}

#[test]
fn an_answer_about_the_old_sign_in_does_not_end_the_new_one() {
    // Arrange
    let mut model = waiting();
    act(&mut model, Msg::SignIn);

    // Act
    act(&mut model, Msg::LoginState(Ok(LoginState::Expired)));
    let between = model.account.login.clone();
    let next = act(&mut model, Msg::SignInStarted(Ok(prompt())));

    // Assert
    assert_eq!(between, Login::Starting);
    assert_eq!(next, [Effect::LoginStatusLater]);
    assert_eq!(model.account.login, Login::Waiting(Some(prompt())));
}

#[test]
fn a_question_that_got_no_answer_is_asked_again() {
    // Arrange
    let mut model = waiting();

    // Act
    let next = act(&mut model, Msg::LoginState(Err(ClientError::Timeout)));

    // Assert
    assert_eq!(next, [Effect::LoginStatusLater]);
    assert_eq!(model.account.login, Login::Waiting(Some(prompt())));
}

#[test]
fn a_window_opened_during_a_sign_in_shows_that_it_waits() {
    // Arrange
    let mut model = window(empty());

    // Act
    let next = act(&mut model, Msg::LoginState(Ok(LoginState::Pending)));

    // Assert
    assert_eq!(model.account.login, Login::Waiting(None));
    assert_eq!(next, [Effect::LoginStatusLater]);
    assert_eq!(act(&mut model, Msg::SignIn), [Effect::LoginStart]);
}

#[test]
fn a_sign_out_warns_only_when_the_server_still_lists_this_computer() {
    for server_revoked in [false, true] {
        // Arrange
        let mut model = window(signed_in());

        // Act
        let calls = act(&mut model, Msg::SignOut);
        act(
            &mut model,
            Msg::SignedOut(Ok(LogoutOutcome { server_revoked })),
        );
        model.update(super::Msg::Status(Ok(empty())));

        // Assert
        assert_eq!(calls, [Effect::Logout]);
        assert_eq!(model.account.not_revoked, !server_revoked);
        assert!(!model.account.is_signed_in());
    }
}

#[test]
fn a_sign_in_the_server_ended_is_looked_at_again() {
    // Arrange
    let mut model = window(signed_in());
    act(&mut model, Msg::LoginState(Ok(LoginState::Approved)));

    // Act
    let next = model.update(super::Msg::Status(Ok(empty())));

    // Assert
    assert_eq!(next, [Effect::LoginStatusLater]);
    assert!(!model.account.is_signed_in());
}
