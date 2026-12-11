//! The server address, the server's folders, signing in and out (AC-1, AC-2, AC-7).

use super::*;
use crate::auth::tests::fake_api::{USER_CODE, VERIFICATION_URL};

fn address(url: &str) -> SetServerParams {
    SetServerParams {
        url: url.to_owned(),
    }
}

fn folders_of(parent: Option<Uuid>) -> ListServerFoldersParams {
    ListServerFoldersParams {
        parent: parent.map(|id| NodeId::parse(&id.to_string()).expect("an id")),
        page: None,
    }
}

#[tokio::test]
async fn every_unusable_address_has_its_own_error_and_the_old_one_stays() {
    // Arrange
    let daemon = signed_out(LinuxFs::new()).await;
    let too_old = ConnectError::UpgradeRequired {
        message: "get 2.0".to_owned(),
        update_url: None,
    };
    let no_url = ConnectError::InvalidConfig {
        field: "sync.server_url",
    };
    let faults = [
        ("http://x", ConnectError::InsecureScheme),
        ("cloud.example", no_url),
        ("https://down.example", ConnectError::Unreachable),
        ("https://new.example", too_old),
    ];

    // Act
    let mut errors = Vec::new();
    for (url, fault) in faults {
        *daemon.network.lock().expect("network") = Err(fault);
        errors.push(daemon.control.set_server(address(url)).await);
    }

    // Assert
    let message = "get 2.0".to_owned();
    let expected = [
        ControlError::HttpsRequired,
        ControlError::HttpsRequired,
        ControlError::ServerUnreachable,
        ControlError::UpgradeRequired { message },
    ];
    assert_eq!(errors, expected.map(Err));
    assert_eq!(daemon.status().await.server_url.as_deref(), Some(URL));
}

#[tokio::test]
async fn the_address_cannot_change_while_signed_in() {
    // Arrange
    let daemon = daemon().await;

    // Act
    let refused = daemon
        .control
        .set_server(address("https://b.example"))
        .await;

    // Assert
    assert_eq!(refused, Err(ControlError::SignedIn));
    assert_eq!(daemon.status().await.server_url.as_deref(), Some(URL));
}

#[tokio::test]
async fn a_token_the_old_server_refused_does_not_go_to_another_address() {
    // Arrange
    let daemon = daemon().await;
    daemon.session.note_sync_error(&SyncError::Unauthorized);

    // Act
    let set = daemon.control.set_server(address("https://b.example"));

    // Assert
    set.await.expect("another address");
    assert!(daemon.tokens.load(ACCOUNT).expect("read").is_none());
}

#[tokio::test]
async fn another_address_ends_a_sign_in_at_the_old_one() {
    // Arrange
    let daemon = signed_out(LinuxFs::new()).await;
    let device_name = "laptop".to_owned();
    let prompt = daemon.control.login_start(LoginStartParams { device_name });
    let prompt = prompt.await.expect("started");
    let pending = daemon.control.login_status().await;

    // Act
    let set = daemon
        .control
        .set_server(address("https://b.example"))
        .await;

    // Assert
    assert_eq!(prompt.user_code, USER_CODE);
    assert_eq!(prompt.verification_url, VERIFICATION_URL);
    assert_eq!(prompt.expires_at, "1970-01-01T00:10:00.000000Z");
    assert_eq!(pending, Ok(LoginState::Pending));
    assert_eq!(set, Ok(()));
    let state = daemon.control.login_status().await;
    assert_eq!(state, Ok(LoginState::SignedOut));
}

#[tokio::test]
async fn only_folders_are_listed_page_by_page() {
    // Arrange
    let daemon = daemon().await;
    let mut made: Vec<_> = (0..5)
        .map(|n| daemon.server.add_folder(ROOT, &format!("folder {n}")))
        .collect();
    let (file, _) = daemon.server.add_file(ROOT, "file", b"content");
    let inner = daemon.server.add_folder(made[0], "inner");

    // Act
    let (mut listed, mut params) = (Vec::new(), folders_of(None));
    loop {
        let page = daemon.control.list_server_folders(params.clone()).await;
        let page = page.expect("a page");
        listed.extend(page.items.iter().map(|f| f.node_id.as_str().to_owned()));
        params.page = page.next;
        if params.page.is_none() {
            break;
        }
    }
    let below = daemon
        .control
        .list_server_folders(folders_of(Some(made[0])));
    let below = below.await.expect("a page").items;
    let of_file = daemon.control.list_server_folders(folders_of(Some(file)));
    let of_file = of_file.await;
    let unknown = folders_of(Some(Uuid::from_u128(77)));
    let of_unknown = daemon.control.list_server_folders(unknown).await;

    // Assert
    made.sort();
    let made: Vec<_> = made.iter().map(Uuid::to_string).collect();
    assert_eq!(listed, made);
    assert_eq!(below.len(), 1);
    assert_eq!(below[0].node_id.as_str(), inner.to_string());
    assert_eq!(below[0].name, "inner");
    assert_eq!(of_file, Err(ControlError::UnknownFolder));
    assert_eq!(of_unknown, Err(ControlError::UnknownFolder));
}

#[tokio::test]
async fn without_a_sign_in_there_are_no_folders_and_no_pairs() {
    // Arrange
    let daemon = signed_out(LinuxFs::new()).await;
    let root = daemon.folder("root");

    // Act
    let folders = daemon.control.list_server_folders(folders_of(None)).await;
    let pairs = daemon.control.list_pairs().await;
    let added = daemon.pair_with(&root, at_path("a", true)).await;

    // Assert
    assert_eq!(folders, Err(ControlError::NotSignedIn));
    assert_eq!(pairs, Err(ControlError::NotSignedIn));
    assert_eq!(added, Err(ControlError::NotSignedIn));
}

#[tokio::test]
async fn a_login_needs_an_address() {
    // Arrange
    let daemon = fresh(LinuxFs::new());
    let device_name = "laptop".to_owned();

    // Act
    let started = daemon.control.login_start(LoginStartParams { device_name });

    // Assert
    assert_eq!(started.await, Err(ControlError::ServerNotSet));
}

#[tokio::test]
async fn a_logout_without_the_server_deletes_the_token_here_and_says_so() {
    // Arrange
    let daemon = daemon().await;
    let down = SyncError::Transport(sc_error::TransportKind::Connect);
    daemon.server.extras.api.refuse_sign_out(down);

    // Act
    let outcome = daemon.control.logout().await.expect("outcome");

    // Assert
    assert!(!outcome.server_revoked);
    assert!(daemon.tokens.load(ACCOUNT).expect("store").is_none());
    let state = daemon.control.login_status().await;
    assert_eq!(state, Ok(LoginState::SignedOut));
    assert_eq!(daemon.status().await.account, None);
}

#[tokio::test]
async fn a_refused_token_signs_out() {
    // Arrange
    let daemon = daemon().await;
    daemon.server.refuse(Some(SyncError::Unauthorized));
    let root = daemon.folder("root");

    // Act
    let added = daemon.pair_with(&root, at_path("a", true)).await;

    // Assert
    assert_eq!(added, Err(ControlError::NotSignedIn));
    let state = daemon.control.login_status().await;
    assert_eq!(state, Ok(LoginState::SignedOut));
}
