//! A folder the system refuses (AC-67): the pair is listed, the others sync, and it goes on after the grant.

use std::os::unix::fs::PermissionsExt;

use super::*;

#[tokio::test]
async fn a_folder_the_system_refuses_is_listed_and_syncs_again_after_the_grant() {
    // Arrange
    let daemon = daemon().await;
    daemon.start_feed();
    let (refused, open) = (daemon.folder("refused"), daemon.folder("open"));
    write(&refused, "kept", "content");
    let first = daemon.pair("refused").await;
    let second = daemon.pair("open").await;
    let (node, other) = (daemon.node_of(first).await, daemon.node_of(second).await);
    until("the file is on the server", async || {
        daemon.on_server(node).len() == 1
    })
    .await;
    let allow = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&refused, mode).expect("mode");
    };

    // Act
    allow(0o000);
    until("the refused pair is listed", async || {
        daemon.status().await.access_denied == [first]
    })
    .await;
    write(&open, "new", "content");
    until("the other pair syncs", async || {
        daemon.on_server(other).len() == 1
    })
    .await;
    allow(0o700);
    write(&refused, "after", "content");
    until("the pair is let in again and syncs", async || {
        daemon.status().await.access_denied.is_empty() && daemon.on_server(node).len() == 2
    })
    .await;

    // Assert
    assert_eq!(daemon.on_server(node), ["after", "kept"]);
    assert_eq!(daemon.state(first).await, PairState::Active);
}
