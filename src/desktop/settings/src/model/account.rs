//! Account tab: the server's address, sign-in by a code, sign-out. The window never sees a password or a token.

use ipc_schema::{DaemonStatus, LoginPrompt, LoginState, LogoutOutcome};

use super::{Answer, Effect};
use crate::text::Shown;

#[derive(Debug)]
pub enum Msg {
    ApplyServer(String),
    ServerApplied(Answer<()>),
    SignIn,
    SignInStarted(Answer<LoginPrompt>),
    LoginState(Answer<LoginState>),
    SignOut,
    SignedOut(Answer<LogoutOutcome>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Login {
    #[default]
    SignedOut,
    Starting,
    /// Without a prompt when the sign-in was begun before this window was opened.
    Waiting(Option<LoginPrompt>),
    /// Signed in, but the daemon has not learned the account from the server yet.
    Approved,
    Denied,
    Expired,
}

#[derive(Debug, Default)]
pub struct Account {
    pub server: Option<String>,
    pub signed_in: bool,
    pub login: Login,
    pub applying: bool,
    /// Counts the addresses the daemon took.
    pub applied: i32,
    pub server_error: Option<Shown>,
    pub login_error: Option<Shown>,
    pub signing_out: bool,
    /// The sign-in is gone here, but the server may still list this computer.
    pub not_revoked: bool,
    /// A question for the state of the sign-in is planned or on its way.
    asking: bool,
}

impl Account {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::ApplyServer(url) => {
                if self.applying {
                    return Vec::new();
                }
                self.applying = true;
                self.server_error = None;
                vec![Effect::SetServer(url)]
            }
            Msg::ServerApplied(answer) => {
                self.applying = false;
                match answer {
                    Ok(()) => {
                        self.applied += 1;
                        // It ends a sign-in that was going.
                        self.login = Login::SignedOut;
                        self.login_error = None;
                        return vec![Effect::Status];
                    }
                    Err(error) => self.server_error = Some(Shown::from(&error)),
                }
                Vec::new()
            }
            Msg::SignIn => {
                if self.login == Login::Starting || self.is_signed_in() {
                    return Vec::new();
                }
                self.login = Login::Starting;
                self.login_error = None;
                self.not_revoked = false;
                vec![Effect::LoginStart]
            }
            Msg::SignInStarted(Ok(prompt)) => {
                self.login = Login::Waiting(Some(prompt));
                self.ask()
            }
            Msg::SignInStarted(Err(error)) => {
                self.login = Login::SignedOut;
                self.login_error = Some(Shown::from(&error));
                Vec::new()
            }
            Msg::LoginState(answer) => self.login_state(answer),
            Msg::SignOut => {
                if self.signing_out {
                    return Vec::new();
                }
                self.signing_out = true;
                self.login_error = None;
                vec![Effect::Logout]
            }
            Msg::SignedOut(answer) => {
                self.signing_out = false;
                match answer {
                    Ok(outcome) => {
                        self.signed_in = false;
                        self.login = Login::SignedOut;
                        self.not_revoked = !outcome.server_revoked;
                        return vec![Effect::Status];
                    }
                    Err(error) => self.login_error = Some(Shown::from(&error)),
                }
                Vec::new()
            }
        }
    }

    pub fn is_signed_in(&self) -> bool {
        self.signed_in || self.login == Login::Approved
    }

    pub(super) fn connected(&mut self) -> Vec<Effect> {
        self.asking = true;
        vec![Effect::LoginStatus]
    }

    /// Calls on their way are answered with an error, so only what waits for the daemon itself is reset.
    pub(super) fn disconnected(&mut self) {
        self.asking = false;
        self.login = Login::SignedOut;
    }

    pub(super) fn status(&mut self, status: &DaemonStatus) -> Vec<Effect> {
        self.server.clone_from(&status.server_url);
        let was_signed_in = std::mem::replace(&mut self.signed_in, status.account.is_some());
        if self.signed_in {
            self.login = Login::SignedOut;
            self.not_revoked = false;
        } else if was_signed_in || self.login == Login::Approved {
            // The server may have ended the sign-in.
            return self.ask();
        }
        Vec::new()
    }

    fn login_state(&mut self, answer: Answer<LoginState>) -> Vec<Effect> {
        self.asking = false;
        // The answer is about the sign-in before this one.
        if self.login == Login::Starting || self.signed_in {
            return Vec::new();
        }
        let waiting = matches!(self.login, Login::Waiting(_));
        match answer {
            Ok(LoginState::Pending) => {
                if !waiting {
                    self.login = Login::Waiting(None);
                }
                return self.ask();
            }
            Ok(LoginState::Approved) => {
                if self.login != Login::Approved {
                    self.login = Login::Approved;
                    return vec![Effect::Status];
                }
            }
            Ok(LoginState::Denied) => self.login = Login::Denied,
            Ok(LoginState::Expired) => self.login = Login::Expired,
            Ok(LoginState::SignedOut) => self.login = Login::SignedOut,
            // The next question may get through.
            Err(_) if waiting => return self.ask(),
            Err(_) => {}
        }
        Vec::new()
    }

    fn ask(&mut self) -> Vec<Effect> {
        if std::mem::replace(&mut self.asking, true) {
            return Vec::new();
        }
        vec![Effect::LoginStatusLater]
    }
}
