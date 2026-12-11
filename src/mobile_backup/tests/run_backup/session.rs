//! AZ-3992: the sign-in of the core, its one stored session, and what a run does with it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mobile_backup::{
    BackupCore, BackupError, BackupOutcome, CheckpointDb, NetworkPolicy, NetworkState, PauseReason,
    RunContext, ServerCheck, ServerTrust, SkipReason, Trigger, TrustError,
};
use sc_config::Secret;
use sync_core::{PersistFailed, SyncError};
use tempfile::TempDir;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::support::api::FakeApi;
use crate::support::ctx;
use crate::support::server::{ROOT, Server};
use crate::support::session::{FakeConnector, FakeTrust, MemoryStore};
use crate::support::source::FakeSource;

const URL: &str = "https://sunnycloud.test";

struct Phone {
    _dir: TempDir,
    core: Arc<BackupCore>,
    store: Arc<MemoryStore>,
    connector: Arc<FakeConnector>,
    trust: Arc<FakeTrust>,
    source: Arc<FakeSource>,
    /// The account the server answers for: its files and the id of its root folder.
    account: Arc<Mutex<(Arc<Server>, Uuid)>>,
}

impl Phone {
    fn new() -> Self {
        let dir = TempDir::new().expect("temp dir");
        let account = Arc::new(Mutex::new((Arc::new(Server::default()), ROOT)));
        let connector = FakeConnector::new(Box::new({
            let account = Arc::clone(&account);
            move || {
                let (server, root) = account.lock().expect("account").clone();
                FakeApi::with_root(server, 50, root)
            }
        }));
        let store = Arc::new(MemoryStore::default());
        let trust = Arc::new(FakeTrust::default());
        let core = Self::core(&dir, &store, &connector, &trust);
        Self {
            _dir: dir,
            core,
            store,
            connector,
            trust,
            source: Arc::new(FakeSource::default()),
            account,
        }
    }

    /// A core over the checkpoint of `dir`, as a new process of the app makes it.
    fn core(
        dir: &TempDir,
        store: &Arc<MemoryStore>,
        connector: &Arc<FakeConnector>,
        trust: &Arc<FakeTrust>,
    ) -> Arc<BackupCore> {
        BackupCore::with_connector(
            Arc::new(CheckpointDb::new(dir.path().join("checkpoint.db"))),
            "1.0.0".to_owned(),
            Arc::clone(store) as _,
            Arc::clone(connector) as _,
            Arc::clone(trust) as _,
        )
    }

    async fn sign_in(&self) -> Result<(), BackupError> {
        self.core
            .exchange_code(
                URL.to_owned(),
                "C1".to_owned(),
                "verifier".to_owned(),
                "Pixel 9".to_owned(),
            )
            .await
    }

    async fn signed_in() -> Self {
        let phone = Self::new();
        phone.sign_in().await.expect("signed in");
        phone
    }

    async fn run(&self) -> Result<BackupOutcome, BackupError> {
        let source = Arc::clone(&self.source);
        self.core.run(ctx(Trigger::FirstSync), source).await
    }

    fn files(&self) -> usize {
        self.account.lock().expect("account").0.file_count()
    }
}

#[tokio::test]
async fn a_reachable_server_gives_a_server_check() {
    // Arrange
    let phone = Phone::new();

    // Act
    let checked = phone.core.set_server(URL.to_owned()).await;

    // Assert
    let trust = ServerTrust::System;
    assert_eq!(checked, Ok(ServerCheck { trust }));
}

#[tokio::test]
async fn a_code_and_its_verifier_become_the_stored_session_of_that_server() {
    // Arrange
    let phone = Phone::new();

    // Act
    phone.sign_in().await.expect("signed in");

    // Assert
    let (_, api, _) = phone.connector.last();
    let exchanged = api.tokens.exchanged.lock().expect("exchanged").clone();
    assert_eq!(exchanged, [("C1".to_owned(), "verifier".to_owned())]);
    let stored = phone.store.stored().expect("a session");
    let expected = (URL, "Pixel 9", "access-1", "refresh-1");
    assert_eq!((&*stored.0, &*stored.1, &*stored.2, &*stored.3), expected);
}

#[tokio::test]
async fn a_refused_code_is_invalid_and_stores_nothing() {
    // Arrange
    let phone = Phone::new();
    let refusing = FakeApi::with_root(Arc::new(Server::default()), 50, ROOT);
    *refusing.tokens.refuse_code.lock().expect("refuse") = true;
    let core = BackupCore::with_connector(
        Arc::new(CheckpointDb::new("unused.db")),
        "1.0.0".to_owned(),
        Arc::clone(&phone.store) as _,
        FakeConnector::new(Box::new(move || Arc::clone(&refusing))),
        Arc::clone(&phone.trust) as _,
    );

    // Act
    let refused = core
        .exchange_code(URL.into(), "C1".into(), "verifier".into(), "Pixel 9".into())
        .await;

    // Assert
    assert_eq!(refused, Err(BackupError::InvalidCode));
    assert!(phone.store.stored().is_none());
}

#[tokio::test]
async fn a_store_that_cannot_write_is_no_sign_in() {
    // Arrange
    let phone = Phone::new();
    phone.store.break_writes();

    // Act
    let refused = phone.sign_in().await;

    // Assert
    assert_eq!(refused, Err(BackupError::SessionStoreUnavailable));
}

#[tokio::test]
async fn without_a_session_a_run_and_a_refresh_connect_to_nothing() {
    // Arrange
    let phone = Phone::new();

    // Act
    let run = phone.run().await;
    let refresh = phone.core.refresh().await;

    // Assert
    assert_eq!(run, Err(BackupError::NotSignedIn));
    assert_eq!(refresh, Err(BackupError::NotSignedIn));
    assert_eq!(phone.connector.count(), 0);
}

#[tokio::test]
async fn a_refused_refresh_signs_the_phone_out() {
    // Arrange
    let phone = Phone::signed_in().await;
    phone.core.refresh().await.expect("a first refresh");
    let (_, api, _) = phone.connector.last();
    *api.tokens.refresh_error.lock().expect("refresh") = Some(SyncError::Unauthorized);

    // Act
    let refused = phone.core.refresh().await;

    // Assert
    assert_eq!(refused, Err(BackupError::TokenRejected));
    assert!(phone.store.stored().is_none());
}

#[tokio::test]
async fn an_unreachable_server_at_refresh_keeps_the_session() {
    // Arrange
    let phone = Phone::signed_in().await;
    *phone.connector.unreachable.lock().expect("unreachable") = true;

    // Act
    let failed = phone.core.refresh().await;

    // Assert
    assert_eq!(failed, Err(BackupError::ServerUnreachable));
    assert!(phone.store.stored().is_some());
}

#[tokio::test]
async fn a_session_refused_during_a_run_signs_the_phone_out() {
    // Arrange
    let phone = Phone::signed_in().await;
    phone.source.add(1, 1024);
    phone.core.refresh().await.expect("connected");
    let (_, api, _) = phone.connector.last();
    api.fail_upload("IMG_1.jpg", SyncError::Unauthorized);

    // Act
    let ended = phone.run().await;

    // Assert
    assert_eq!(ended, Err(BackupError::TokenRejected));
    assert!(phone.store.stored().is_none());
}

#[tokio::test]
async fn sign_out_revokes_the_session_and_clears_the_store() {
    // Arrange
    let phone = Phone::signed_in().await;

    // Act
    phone.core.sign_out().await.expect("signed out");

    // Assert
    let (_, api, _) = phone.connector.last();
    assert_eq!(*api.tokens.sign_outs.lock().expect("sign outs"), 1);
    assert!(phone.store.stored().is_none());
}

#[tokio::test]
async fn sign_out_clears_the_store_when_the_server_cannot_be_reached() {
    // Arrange
    let phone = Phone::signed_in().await;
    *phone.connector.unreachable.lock().expect("unreachable") = true;

    // Act
    phone.core.sign_out().await.expect("signed out");

    // Assert
    assert!(phone.store.stored().is_none());
    assert_eq!(phone.run().await, Err(BackupError::NotSignedIn));
}

#[tokio::test]
async fn a_rotation_keeps_the_server_and_the_label_and_one_after_the_sign_out_stores_nothing() {
    // Arrange
    let phone = Phone::signed_in().await;
    phone.core.refresh().await.expect("connected");
    let (_, _, credentials) = phone.connector.last();
    let pair = |name: &str| {
        (
            Secret::new(format!("a{name}")),
            Secret::new(format!("r{name}")),
        )
    };

    // Act
    let (access, refresh) = pair("2");
    credentials.on_rotated(access, refresh).expect("stored");
    let rotated = phone.store.stored().expect("a session");
    phone.core.sign_out().await.expect("signed out");
    let (access, refresh) = pair("3");
    let late = credentials.on_rotated(access, refresh);

    // Assert
    let expected = (URL, "Pixel 9", "a2", "r2");
    assert_eq!(
        (&*rotated.0, &*rotated.1, &*rotated.2, &*rotated.3),
        expected
    );
    assert_eq!(late, Err(PersistFailed));
    assert!(phone.store.stored().is_none());
    assert!(credentials.bearer().is_err());
}

#[tokio::test]
async fn the_same_account_signs_in_again_without_a_second_upload_and_another_one_gets_every_photo()
{
    // Arrange
    let phone = Phone::signed_in().await;
    phone.source.add(1, 1024);
    phone.source.add(2, 1024);
    phone.run().await.expect("the first run");

    // Act
    phone.core.sign_out().await.expect("signed out");
    phone.sign_in().await.expect("the same account");
    phone.run().await.expect("a run");
    let hashed_again = phone.connector.last().1.record().hashed.len();
    let first_account = phone.files();
    phone.core.sign_out().await.expect("signed out");
    *phone.account.lock().expect("account") = (Arc::new(Server::default()), Uuid::from_u128(7));
    phone.sign_in().await.expect("another account");
    phone.run().await.expect("a run");

    // Assert
    assert_eq!((hashed_again, first_account), (0, 2));
    assert_eq!(phone.files(), 2, "photos the second account has");
}

#[tokio::test]
async fn a_run_without_a_network_is_paused_before_anything_connects() {
    // Arrange
    let phone = Phone::signed_in().await;
    let connected = phone.connector.count();
    let network_policy = NetworkPolicy {
        wifi_only: true,
        network: NetworkState::Offline,
    };

    // Act
    let outcome = phone
        .core
        .run(
            RunContext {
                network_policy,
                ..ctx(Trigger::CatchUp)
            },
            phone.source.clone(),
        )
        .await;

    // Assert
    let paused = PauseReason::NoNetwork;
    assert_eq!(outcome, Ok(BackupOutcome::Paused(paused)));
    assert_eq!(phone.core.status().expect("status").paused, Some(paused));
    assert_eq!(phone.connector.count(), connected);
}

#[tokio::test]
async fn a_cancel_while_the_run_still_connects_ends_it_and_the_next_run_completes() {
    // Arrange
    let phone = Phone::signed_in().await;
    phone.source.add(1, 1024);
    let hold = Arc::new((Notify::new(), Notify::new()));
    *phone.connector.hold.lock().expect("hold") = Some(Arc::clone(&hold));

    // Act
    let (cancelled, second, ()) = tokio::join!(phone.run(), phone.run(), async {
        hold.0.notified().await;
        phone.core.cancel();
        *phone.connector.hold.lock().expect("hold") = None;
        hold.1.notify_one();
    });
    let after_cancel = phone.files();
    let next = phone.run().await;

    // Assert
    assert_eq!(cancelled, Ok(BackupOutcome::Partial { remaining: 0 }));
    let already = SkipReason::AlreadyRunning;
    assert_eq!(second, Ok(BackupOutcome::Skipped(already)));
    assert_eq!(after_cancel, 0);
    assert_eq!(next, Ok(BackupOutcome::Completed));
    assert_eq!(phone.files(), 1);
}

#[tokio::test]
async fn a_sign_out_ends_the_run_in_progress_first() {
    // Arrange
    let phone = Phone::signed_in().await;
    phone.source.add(1, 1024);
    phone.core.refresh().await.expect("connected");
    let gate = phone.connector.last().1.hold_uploads();

    // Act
    let both = async {
        tokio::join!(phone.run(), async {
            gate.entered.notified().await;
            phone.core.sign_out().await
        })
    };
    let (run, signed_out) = tokio::time::timeout(Duration::from_secs(5), both)
        .await
        .expect("the sign-out waited for the run and the run ended");

    // Assert
    assert_eq!(run, Ok(BackupOutcome::Partial { remaining: 1 }));
    assert_eq!(signed_out, Ok(()));
    assert_eq!(phone.files(), 0);
    assert!(phone.store.stored().is_none());
}

#[tokio::test]
async fn a_server_behind_an_authority_the_user_added_is_marked_so_also_after_a_restart() {
    // Arrange
    let mut phone = Phone::new();
    phone.trust.answer(Ok(ServerTrust::UserAdded));

    // Act
    let checked = phone.core.set_server(URL.to_owned()).await;
    phone.sign_in().await.expect("signed in");
    phone.core = Phone::core(&phone._dir, &phone.store, &phone.connector, &phone.trust);
    let after_restart = phone.core.status().expect("status").server_trust;

    // Assert
    let trust = ServerTrust::UserAdded;
    assert_eq!(checked, Ok(ServerCheck { trust }));
    assert_eq!(after_restart, Some(trust));
    let asked = phone.trust.asked.lock().expect("asked").clone();
    let chain = vec![b"leaf".to_vec(), b"intermediate".to_vec()];
    let one = ("sunnycloud.test".to_owned(), chain);
    assert_eq!(asked, [one.clone(), one]);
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
