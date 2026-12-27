//! AZ-3996: what the core does with the phone's answer about the server's certificate.

use mobile_backup::{
    BackupError, BackupOutcome, NetworkPolicy, NetworkState, RunContext, ServerCheck, ServerTrust,
    Trigger, TrustError,
};

use crate::run_backup::support::ctx;
use crate::run_backup::support::phone::{Phone, URL};

#[tokio::test]
async fn a_server_behind_an_authority_the_user_added_is_marked_so_also_after_a_restart() {
    // Arrange
    let mut phone = Phone::new();
    phone.trust.answer(Ok(ServerTrust::UserAdded));

    // Act
    let checked = phone.core.set_server(URL.to_owned()).await;
    phone.sign_in().await.expect("signed in");
    phone.restart();
    let after_restart = phone.core.status().expect("status").server_trust;

    // Assert
    let trust = ServerTrust::UserAdded;
    assert_eq!(checked, Ok(ServerCheck { trust }));
    assert_eq!(after_restart, Some(trust));
    let asked = phone.trust.asked.lock().expect("asked").clone();
    let chain = vec![b"leaf".to_vec(), b"intermediate".to_vec()];
    let one = ("sunnycloud.test".to_owned(), chain);
    assert_eq!(
        asked,
        [one.clone(), one.clone(), one],
        "the address, the code, the session"
    );
}

#[tokio::test]
async fn a_certificate_the_phone_stopped_trusting_ends_the_connection_and_the_status_says_so() {
    // Arrange
    let phone = Phone::signed_in().await;
    phone.run().await.expect("a first run");
    phone.source.add(1, 1024);
    let connected = phone.connector.count();
    phone.trust.answer(Err(TrustError::NotTrusted));

    // Act
    let refused = phone.run().await;
    let status = phone.core.status().expect("status");
    phone.trust.answer(Ok(ServerTrust::System));
    let next = phone.run().await;

    // Assert
    assert_eq!(refused, Err(BackupError::ServerUnreachable));
    assert_eq!(
        phone.connector.count(),
        connected + 2,
        "a new client, then one more"
    );
    let error = status.last_error.expect("the reason in the status");
    assert_eq!(error.message, "server unreachable");
    assert_eq!(next, Ok(BackupOutcome::Completed));
    assert_eq!(phone.files(), 1);
    assert_eq!(phone.core.status().expect("status").last_error, None);
}

#[tokio::test]
async fn an_address_whose_certificate_the_phone_does_not_trust_is_unreachable() {
    // Arrange
    let phone = Phone::new();
    phone.trust.answer(Err(TrustError::NotTrusted));

    // Act
    let refused = phone.core.set_server(URL.to_owned()).await;

    // Assert
    assert_eq!(refused, Err(BackupError::ServerUnreachable));
}

#[tokio::test]
async fn a_run_that_gets_no_connection_drops_the_pause_of_the_run_before() {
    // Arrange
    let phone = Phone::signed_in().await;
    let network_policy = NetworkPolicy {
        wifi_only: true,
        network: NetworkState::Offline,
    };
    let offline = RunContext {
        network_policy,
        ..ctx(Trigger::CatchUp)
    };
    phone
        .core
        .run(offline, phone.source.clone())
        .await
        .expect("paused");
    phone.trust.answer(Err(TrustError::NotTrusted));

    // Act
    let refused = phone.run().await;

    // Assert
    let status = phone.core.status().expect("status");
    assert_eq!(refused, Err(BackupError::ServerUnreachable));
    assert_eq!(status.paused, None, "the reason of the run before");
    let error = status.last_error.map(|error| error.message);
    assert_eq!(error.as_deref(), Some("server unreachable"));
}
