//! What runs when the user signs in, and what stays when they do not.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ipc_schema::LoginState;
use sc_clock::{Clock, ManualClock, SystemClock, Timestamp};
use sync_core::SyncError;
use sync_core_proto::RetryPolicy;
use uuid::Uuid;

use super::account::SignedIn;
use crate::auth::tests::ACCOUNT;
use crate::auth::token_store::{Token, TokenStore};
use crate::control::tests::{self, Daemon, on_disk, signed_out, until, write};
use crate::feed_loop::FeedServer;
use crate::local_index::{Entry, EntryState};
use crate::pair_worker::tests::server::FakeServer;
use crate::platform_fs::FileId;
use crate::platform_fs::unix::UnixFs;

impl Daemon<UnixFs> {
    fn start(&self, clock: Arc<dyn Clock>) -> tokio::task::AbortHandle {
        let parts = SignedIn {
            control: Arc::clone(&self.control),
            session: Arc::clone(&self.session),
            index: Arc::clone(&self.index),
            pairs: Arc::clone(&self.pairs),
            clock,
            retry: RetryPolicy {
                base: Duration::from_millis(5),
                max: Duration::from_millis(20),
                max_attempts_per_block: 1,
            },
        };
        tokio::spawn(async move { parts.run().await }).abort_handle()
    }

    fn has(&self, name: &str) -> bool {
        self.server.names().iter().any(|known| known == name)
    }

    fn store_token(&self) {
        let token = Token::new("a token".to_owned());
        self.tokens.save(ACCOUNT, &token).expect("saved");
    }
}

fn system() -> Arc<dyn Clock> {
    Arc::new(SystemClock::new())
}

/// A pair of the last run with one file that is on the server, and the folder.
async fn synced() -> (Daemon<UnixFs>, String) {
    let daemon = tests::daemon().await;
    let root = daemon.folder("root");
    write(&root, "first", "content");
    daemon.pair("root").await;
    let run = daemon.start(system());
    until("the file is sent and known as sent", async || {
        let entry = daemon.index.get_entry(1, "first").expect("index");
        entry.is_some_and(|entry| entry.state == EntryState::Synced && entry.node_id.is_some())
    })
    .await;
    run.abort();
    daemon.pairs.stop_all();
    daemon.pairs.ended().await;
    (daemon, root)
}

#[tokio::test]
async fn pairs_run_only_while_the_user_is_signed_in() {
    // Arrange
    let (daemon, root) = synced().await;
    daemon.start(system());
    until("the pair runs", async || daemon.pairs.is_running(1)).await;

    // Act
    daemon.session.note_sync_error(&SyncError::Unauthorized);
    until("the pair stops", async || !daemon.pairs.is_running(1)).await;
    write(&root, "second", "content");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let sent_signed_out = daemon.has("second");
    daemon.sign_in().await;

    // Assert
    until("the new file is sent", async || daemon.has("second")).await;
    assert!(!sent_signed_out);
}

#[tokio::test]
async fn a_server_that_is_away_at_the_start_is_tried_again() {
    // Arrange
    let (daemon, root) = synced().await;
    daemon.server.set_offline(true);
    write(&root, "second", "content");
    daemon.start(system());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let state = daemon.session.login_status();

    // Act
    daemon.server.set_offline(false);

    // Assert
    until("the new file is sent", async || daemon.has("second")).await;
    assert_eq!(state, LoginState::Approved);
}

#[tokio::test]
async fn an_account_that_is_active_again_gets_a_new_client() {
    // Arrange
    let (daemon, _) = synced().await;
    daemon.start(system());
    until("the pair runs", async || daemon.pairs.is_running(1)).await;
    let active_again = Arc::<FakeServer>::default();

    // Act
    daemon.server.suspend();
    until("the pair stops", async || !daemon.pairs.is_running(1)).await;
    *daemon.network.lock().expect("network") = Ok(Arc::clone(&active_again));

    // Assert
    let client = daemon.control.connection().client();
    until("the pair runs with the new client", async || {
        let client = client.borrow().clone();
        daemon.pairs.is_running(1) && client.is_some_and(|it| Arc::ptr_eq(&it, &active_again))
    })
    .await;
    assert_eq!(daemon.session.login_status(), LoginState::Approved);
}

#[tokio::test]
async fn the_files_of_another_account_are_compared_and_not_deleted() {
    // Arrange
    let (daemon, root) = synced().await;
    let folder = daemon.index.pairs().expect("pairs")[0].server_node_id;
    let entry = daemon.index.get_entry(1, "first").expect("index");
    let node = entry.and_then(|entry| entry.node_id).expect("a node");
    daemon.server.remove(node);
    let other = Uuid::from_u128(99);
    daemon.index.note_account(other).expect("another account");

    // Act
    daemon.start(system());

    // Assert
    until("the file is sent again", async || {
        daemon.server.files_below(folder).contains_key("first")
    })
    .await;
    assert!(Path::new(&root).join("first").exists());
}

/// The entry of a download is written before its file gets the name. A daemon stopped in between must not take the
/// missing file for a delete of the user.
#[tokio::test]
async fn a_download_cut_off_by_a_stop_is_never_a_delete_on_the_server() {
    // Arrange
    let (daemon, root) = synced().await;
    let folder = daemon.index.pairs().expect("pairs")[0].server_node_id;
    let (node, revision) = daemon.server.add_file(folder, "theirs", b"content");
    let first = daemon.index.get_entry(1, "first").expect("index");
    let first = first.expect("an entry");
    let unfinished = Entry {
        rel_path: "theirs".to_owned(),
        node_id: Some(node),
        revision_id: Some(revision),
        file_id: FileId {
            index: first.file_id.index + 1,
            ..first.file_id
        },
        ..first
    };
    let cursor = daemon.index.cursor().expect("index").expect("a cursor");
    let page = daemon.server.poll_changes(cursor, Duration::ZERO).await;
    let page = page.expect("a page");
    let taken = daemon.index.take_rows(&page.items, page.next_cursor);
    taken.expect("the row is stored");
    daemon.index.begin_write(&unfinished, node).expect("begun");

    let pair = daemon.index.get_pair(1).expect("index").expect("pair");

    // Act: no feed yet, so nothing but the start of the pair can put it right.
    let started = daemon.pairs.start(&pair, Arc::clone(&daemon.server));
    write(&root, "second", "content");

    // Assert
    assert!(started.is_ok(), "{started:?}");
    until("the pair sends", async || daemon.has("second")).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(daemon.server.node(node).is_some(), "not deleted there");
    let entry = daemon.index.get_entry(1, "theirs").expect("index");
    assert!(entry.is_none(), "the file is still to be fetched");
}

#[tokio::test]
async fn a_token_without_the_address_of_its_server_is_deleted() {
    // Arrange
    let daemon = tests::fresh(on_disk);
    daemon.store_token();

    // Act
    daemon.start(system());

    // Assert
    until("the token is gone", async || {
        daemon.tokens.load(ACCOUNT).expect("read").is_none()
    })
    .await;
    assert_eq!(daemon.session.login_status(), LoginState::SignedOut);
}

#[tokio::test]
async fn a_token_store_that_cannot_be_read_is_asked_again() {
    // Arrange
    let daemon = signed_out(on_disk).await;
    daemon.store_token();
    let file = daemon.tokens.path_for(ACCOUNT);
    let set_mode = |mode| fs::set_permissions(&file, fs::Permissions::from_mode(mode));
    set_mode(0o644).expect("mode");
    let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(0)));
    daemon.start(Arc::clone(&clock) as Arc<dyn Clock>);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let before = daemon.session.login_status();

    // Act
    set_mode(0o600).expect("mode");

    // Assert
    until("signed in", async || {
        clock.tick(Duration::from_secs(60));
        daemon.session.login_status() == LoginState::Approved
    })
    .await;
    assert_eq!(before, LoginState::SignedOut);
}
