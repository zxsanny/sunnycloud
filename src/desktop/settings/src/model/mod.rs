//! What the window knows and does, without the window: every user action and every answer of the daemon is a
//! [`Msg`], and [`Model::update`] turns it into calls to make ([`Effect`]). The screens only show the model.
//! Nothing here is stored: after a start everything comes from the daemon (15 §5).

pub mod account;
pub mod attention;
pub mod folders;
pub mod list;
pub mod refresh;
pub mod rules;
pub mod settings;
pub mod status;

use ipc_schema::{DaemonStatus, HoldDecision, NodeId, PageToken, PairId, PairSpec, SettingsPatch};

use crate::daemon_client::ClientError;
use crate::text::Shown;

/// What the daemon answered to one call.
pub type Answer<T> = Result<T, ClientError>;

/// Number of a question whose answer is dropped when a newer one was asked.
pub type Ticket = u64;

#[derive(Debug)]
pub enum Msg {
    Connected,
    Disconnected(ClientError),
    Status(Answer<DaemonStatus>),
    StartDaemon,
    StartFailed,
    OpenLicences,
    /// The notices file was not opened.
    LicencesFailed,
    Account(account::Msg),
    Folders(folders::Msg),
    Rules(rules::Msg),
    Settings(settings::Msg),
    Lists(status::Msg),
    Attention(attention::Msg),
}

/// One call to the daemon or to the system. What comes of it is a [`Msg`] again.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Subscribe,
    Status,
    SetServer(String),
    LoginStart,
    LoginStatus,
    /// After a pause of [`refresh::INTERVAL`].
    LoginStatusLater,
    Logout,
    ListFolders(Ticket, Option<NodeId>, Option<PageToken>),
    AddPair(PairSpec),
    PausePair(PairId),
    ResumePair(PairId),
    RemovePair(PairId),
    SetRules(PairId, String),
    GetSettings,
    SetSettings(settings::Key, SettingsPatch),
    ListSkipped(Ticket, Option<PageToken>),
    ListEscaped(Ticket, Option<PageToken>),
    ListProblems(Ticket, Option<PageToken>),
    ResolveHold(PairId, HoldDecision),
    PickFolder,
    StartDaemon,
    OpenLicences,
}

/// Which page the window shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Link {
    /// Nothing is known yet.
    #[default]
    Connecting,
    Connected,
    NotRunning,
    /// The daemon may run, but it cannot be used.
    Refused(Shown),
}

#[derive(Debug, Default)]
pub struct Model {
    pub link: Link,
    /// The "Start sunnycloud" button did not work.
    pub start_failed: bool,
    /// The last "Open licences" did not work: the file is not installed, or nothing opens it.
    pub licences_failed: bool,
    /// The last one the daemon sent on this connection.
    pub status: Option<DaemonStatus>,
    pub account: account::Account,
    pub folders: folders::Folders,
    pub rules: rules::Rules,
    pub settings: settings::SettingsTab,
    pub lists: status::Lists,
    pub attention: attention::Attention,
}

impl Model {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Connected => self.connected(),
            Msg::Disconnected(cause) => {
                self.link = match cause {
                    ClientError::DaemonNotRunning => Link::NotRunning,
                    other => Link::Refused(Shown::from(&other)),
                };
                self.status = None;
                self.account.disconnected();
                Vec::new()
            }
            Msg::Status(Ok(status)) => self.status(status),
            Msg::Status(Err(error)) => {
                tracing::warn!(%error, "the status was not read");
                Vec::new()
            }
            Msg::StartDaemon => {
                self.start_failed = false;
                vec![Effect::StartDaemon]
            }
            Msg::StartFailed => {
                self.start_failed = true;
                Vec::new()
            }
            Msg::OpenLicences => {
                self.licences_failed = false;
                vec![Effect::OpenLicences]
            }
            Msg::LicencesFailed => {
                self.licences_failed = true;
                Vec::new()
            }
            Msg::Account(msg) => self.account.update(msg),
            Msg::Folders(msg) => self.folders.update(msg),
            Msg::Rules(msg) => self.rules.update(msg),
            Msg::Settings(msg) => self.settings.update(msg),
            Msg::Lists(msg) => self.lists.update(msg, self.status.as_ref()),
            Msg::Attention(msg) => self.attention.update(msg),
        }
    }

    fn connected(&mut self) -> Vec<Effect> {
        self.link = Link::Connected;
        self.start_failed = false;
        let mut effects = vec![Effect::Subscribe, Effect::Status, Effect::GetSettings];
        effects.extend(self.account.connected());
        effects
    }

    fn status(&mut self, status: DaemonStatus) -> Vec<Effect> {
        let mut effects = self.account.status(&status);
        self.rules.status(&status);
        self.attention.status(&status);
        effects.extend(self.lists.status(&status));
        self.status = Some(status);
        effects
    }
}

#[cfg(test)]
pub(crate) mod tests;
