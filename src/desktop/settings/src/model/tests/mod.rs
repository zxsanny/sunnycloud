//! The rules of every screen, from the user's action to the call, and from the answer to what is shown.

mod account;
mod attention;
mod folders;
mod rules;
mod settings;
mod status;

use ipc_schema::{AccountView, ControlError, DaemonStatus, NodeId, PairId, PairState, PairView};

use super::*;
use crate::daemon_client::ClientError;

pub(super) fn empty() -> DaemonStatus {
    DaemonStatus {
        server_url: Some("https://cloud.example".to_owned()),
        account: None,
        pairs: Vec::new(),
        skipped_count: 0,
        escaped_count: 0,
        problem_count: 0,
        holds: Vec::new(),
        update_available: None,
        access_denied: Vec::new(),
        watcher_degraded: Vec::new(),
    }
}

pub(super) fn signed_in() -> DaemonStatus {
    DaemonStatus {
        account: Some(AccountView {
            account_id: "a1".to_owned(),
        }),
        ..empty()
    }
}

pub(super) fn node(number: u8) -> NodeId {
    NodeId::parse(&format!("00000000-0000-4000-8000-0000000000{number:02x}")).expect("node id")
}

pub(super) fn pair(id: i64, state: PairState, rules: &str) -> PairView {
    PairView {
        pair_id: PairId(id),
        local_root: format!("/home/m/pair{id}"),
        server_node_id: node(1),
        state,
        rules_text: rules.to_owned(),
    }
}

/// A connected window that has this status.
pub(super) fn window(status: DaemonStatus) -> Model {
    let mut model = Model::default();
    model.update(Msg::Connected);
    model.update(Msg::Status(Ok(status)));
    model
}

pub(super) fn refused<T>(error: ControlError) -> Answer<T> {
    Err(ClientError::Control(error))
}

#[test]
fn a_new_connection_reads_everything_the_window_shows() {
    // Arrange
    let mut model = Model::default();

    // Act
    let effects = model.update(Msg::Connected);

    // Assert
    assert_eq!(
        effects,
        [
            Effect::Subscribe,
            Effect::Status,
            Effect::GetSettings,
            Effect::LoginStatus
        ]
    );
    assert_eq!(model.link, Link::Connected);
}

#[test]
fn an_endpoint_of_another_user_is_not_a_daemon_that_is_not_running() {
    // Arrange
    let mut model = window(empty());

    // Act
    model.update(Msg::Disconnected(ClientError::EndpointUntrusted(
        "uid 0".to_owned(),
    )));

    // Assert
    assert!(matches!(model.link, Link::Refused(_)));
    model.update(Msg::Disconnected(ClientError::DaemonNotRunning));
    assert_eq!(model.link, Link::NotRunning);
    assert_eq!(
        model.status, None,
        "nothing old is shown as the daemon's state"
    );
}

#[test]
fn open_licences_asks_the_system_and_a_failure_is_shown_until_the_next_try() {
    // Arrange
    let mut model = Model::default();

    // Act
    let effects = model.update(Msg::OpenLicences);
    model.update(Msg::LicencesFailed);
    let shown = model.licences_failed;
    model.update(Msg::OpenLicences);

    // Assert
    assert_eq!(effects, vec![Effect::OpenLicences]);
    assert!(shown);
    assert!(!model.licences_failed);
}
