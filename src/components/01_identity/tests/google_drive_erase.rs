//! AZ-4732: the Google Drive connection at an account erase and in the audit log. Real PostgreSQL, the in-process
//! provider as Google, 04's real master keyring.
//! AC-1 a `deleting` account's connection is deleted and revoked once, a live account's is left alone; AC-2 a failed
//! revoke still deletes it with a warning; AC-3 connect and disconnect each write one mandatory event with ids only,
//! and a failing audit insert fails the change and leaves the connection as it was.

use crate::support;

use contracts::{DriveConnectionService, DriveGrantRevoker};
use support::drive::{consent, drive_world, stored_row};
use support::logs::LogCapture;
use support::sign_in::HOST;
use support::{audit, fixtures};
use tracing::Level;

const CONNECTED: &str = "{\"action\": \"google_drive_connected\"}";
const DISCONNECTED: &str = "{\"action\": \"google_drive_disconnected\"}";

async fn connected_world() -> support::drive::DriveWorld {
    let world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await
        .expect("connect");
    world
}

#[tokio::test]
async fn an_erased_account_s_connection_is_deleted_and_revoked_once() {
    // Arrange
    let mut world = connected_world().await;
    let account = world.person.account_id;
    let refresh_token = world
        .idp
        .live_refresh_tokens()
        .pop()
        .expect("refresh token");
    fixtures::set_account_state(&mut world.conn, account, "deleting").await;

    // Act
    let first = world.service.revoke_for_erase(account).await;
    let second = world.service.revoke_for_erase(account).await;

    // Assert
    assert!(first.is_ok() && second.is_ok(), "{first:?} {second:?}");
    assert!(stored_row(&mut world.conn, account).await.is_none());
    assert_eq!(world.idp.revocations(), vec![refresh_token], "revoked once");
    assert!(world.idp.live_refresh_tokens().is_empty());
    assert!(
        audit::of(&mut world.conn, "sign_in")
            .await
            .iter()
            .all(|row| row.detail.as_deref() != Some(DISCONNECTED)),
        "the erase has its own event"
    );
}

#[tokio::test]
async fn a_live_account_s_connection_is_left_alone() {
    // Arrange
    let mut world = connected_world().await;
    let account = world.person.account_id;

    // Act
    let result = world.service.revoke_for_erase(account).await;

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(stored_row(&mut world.conn, account).await.is_some());
    assert!(world.idp.revocations().is_empty());
}

#[tokio::test]
async fn a_failed_revoke_at_erase_still_deletes_and_logs_a_warning() {
    // Arrange
    let logs = LogCapture::install();
    let mut world = connected_world().await;
    let account = world.person.account_id;
    fixtures::set_account_state(&mut world.conn, account, "deleting").await;
    world
        .idp
        .behave(|behaviour| behaviour.revoke_status = Some(503));

    // Act
    let result = world.service.revoke_for_erase(account).await;

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(stored_row(&mut world.conn, account).await.is_none());
    assert_eq!(world.idp.revocations().len(), 1);
    assert_eq!(
        logs.at(Level::WARN, "deleted but not revoked").len(),
        1,
        "{:?}",
        logs.lines()
    );
}

#[tokio::test]
async fn connect_and_disconnect_each_write_one_event_with_ids_only() {
    // Arrange
    let mut world = connected_world().await;
    let person = world.person.clone();

    // Act
    world.service.disconnect(&person).await.expect("disconnect");
    world
        .service
        .disconnect(&person)
        .await
        .expect("a second disconnect");

    // Assert
    let rows: Vec<_> = audit::of(&mut world.conn, "sign_in")
        .await
        .into_iter()
        .filter(|row| row.actor_account_id == Some(person.account_id))
        .collect();
    let details: Vec<_> = rows.iter().map(|row| row.detail.as_deref()).collect();
    assert_eq!(
        details,
        vec![Some(CONNECTED), Some(DISCONNECTED)],
        "{rows:?}"
    );
    for row in &rows {
        assert_eq!(row.actor_session_id, Some(person.session_or_device_id));
        assert_eq!(row.subject_type.as_deref(), Some("account"));
        assert_eq!(row.subject_id, Some(person.account_id));
        assert!(!format!("{row:?}").contains('@'), "{row:?}");
    }
}

#[tokio::test]
async fn a_failing_audit_insert_fails_the_connect_and_the_disconnect() {
    // Arrange
    let mut world = drive_world().await;
    let (callback, binding) = consent(&world, &world.person).await;
    let account = world.person.account_id;
    audit::block_inserts(&mut world.conn).await;

    // Act
    let connect = world
        .service
        .complete(&world.person, callback, &binding, HOST)
        .await;

    // Assert
    assert!(connect.is_err(), "{connect:?}");
    assert!(stored_row(&mut world.conn, account).await.is_none());

    // Arrange
    let mut world = connected_world().await;
    let account = world.person.account_id;
    audit::block_inserts(&mut world.conn).await;

    // Act
    let disconnect = world.service.disconnect(&world.person).await;

    // Assert
    assert!(disconnect.is_err(), "{disconnect:?}");
    assert!(stored_row(&mut world.conn, account).await.is_some());
    assert!(world.idp.revocations().is_empty());
}
