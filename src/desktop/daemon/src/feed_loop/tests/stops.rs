use sync_core::SyncError;

use super::*;

/// AC-3 and AC-4: whatever was stored or applied before the stop, the end is the same.
#[tokio::test]
async fn a_daemon_killed_between_two_pages_goes_on_where_it_was() {
    for pages in 0..4 {
        // Arrange
        let mut c = computer().await;
        let node = c.a.synced_file("edited", SMALL);
        let gone = c.a.synced_file("gone", SMALL);
        c.is_up_to_date();
        for i in 0..8 {
            c.server.add_file(c.a.top, &format!("{i}"), SMALL);
        }
        c.server.edit(node, LARGE);
        c.server.remove(gone);
        c.server.break_feed_after(Some(pages));

        // Act
        c.start();
        let answered = c.server.polls().answered;
        until("the connection broke", || {
            c.server.polls().answered > answered + pages + 2
        })
        .await;
        let before = files(&c.a).len();
        c.kill().await;
        c.server.break_feed_after(None);
        c.start();
        c.settles().await;

        // Assert
        assert_eq!(before, 2, "nothing is applied before the end of the feed");
        assert_eq!(files(&c.a).len(), 9, "after {pages} pages");
        let calls = c.server.calls();
        assert_eq!(calls, vec!["download"; 9], "after {pages} pages");
    }
}

/// AC-6.
#[tokio::test]
async fn a_revoked_token_ends_the_loop_and_keeps_the_pairs() {
    // Arrange
    let mut c = computer().await;
    c.a.synced_file("a", SMALL);
    c.start();
    c.settles().await;

    // Act
    c.server.refuse_polls(Some(SyncError::Unauthorized));
    c.ended().await;

    // Assert
    assert_eq!(c.session.login_status(), LoginState::SignedOut);
    assert_eq!(c.pairs.ids().len(), 2);
    assert!(c.a.entry("a").is_some() && c.cursor().is_some());
}

#[tokio::test]
async fn a_revoked_token_met_by_a_download_ends_the_loop_too() {
    // Arrange
    let mut c = computer().await;
    c.server.refuse_download(Some(SyncError::Unauthorized));
    c.server.add_file(c.a.top, "a", LARGE);

    // Act
    c.start();
    c.ended().await;

    // Assert
    assert_eq!(c.session.login_status(), LoginState::SignedOut);
}

#[tokio::test]
async fn an_unreachable_server_only_delays_the_news() {
    // Arrange
    let mut c = computer().await;
    c.start();
    c.settles().await;

    // Act
    c.server.set_offline(true);
    c.server.add_file(c.a.top, "a", SMALL);
    let answered = c.server.polls().answered;
    until("polls failed", || c.server.polls().answered > answered + 2).await;
    let offline = files(&c.a).len();
    c.server.set_offline(false);
    c.settles().await;

    // Assert
    assert_eq!(offline, 0);
    assert_eq!(c.session.login_status(), LoginState::Approved);
}
