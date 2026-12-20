//! `DriveImport` 0x25 (AZ-4725): a socket hears its own account's Google Drive import from the moment it opens,
//! with no `Subscribe`, and never another account's.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::{
    DriveImportNotifier, DriveImportProgress, DriveImportSubscription, DriveRunFailure,
    DriveRunState, DriveSkippedFile,
};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::support::{Client, Realtime, admin_headers, ping};
use crate::auth::support::{ADMIN_ACCOUNT, MEMBER_ACCOUNT};

const VECTORS: &str = include_str!("../../fixtures/realtime_frames.txt");

fn vector(name: &str) -> Vec<u8> {
    let line = VECTORS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no vector `{name}`"));
    (0..line.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&line[at..at + 2], 16).expect("hex"))
        .collect()
}

/// Every socket's subscription, fed by hand.
#[derive(Default)]
struct TestImports {
    subscribers: Mutex<Vec<mpsc::UnboundedSender<Arc<DriveImportProgress>>>>,
}

impl TestImports {
    fn subscribers(&self) -> usize {
        self.subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

impl DriveImportNotifier for TestImports {
    fn notify(&self, progress: DriveImportProgress) {
        let progress = Arc::new(progress);
        for subscriber in self
            .subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            // A subscriber whose socket ended has dropped its receiver; there is nobody to tell.
            let _delivered = subscriber.send(Arc::clone(&progress)).is_ok();
        }
    }

    fn subscribe(&self) -> Box<dyn DriveImportSubscription> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sender);
        Box::new(TestSubscription(receiver))
    }
}

struct TestSubscription(mpsc::UnboundedReceiver<Arc<DriveImportProgress>>);

#[contracts::async_trait]
impl DriveImportSubscription for TestSubscription {
    async fn next(&mut self) -> Arc<DriveImportProgress> {
        match self.0.recv().await {
            Some(progress) => progress,
            None => std::future::pending().await,
        }
    }
}

/// The `drive_import_running` row of the vector file, of `account`.
fn running(account: Uuid) -> DriveImportProgress {
    DriveImportProgress {
        account,
        run: Uuid::from_slice(&(0x60..0x70).collect::<Vec<u8>>()).expect("16 bytes"),
        state: DriveRunState::Running,
        failure: None,
        files_total: 10,
        files_done: 4,
        bytes_total: 10_000,
        bytes_done: 4_000,
        free_bytes: Some(1_200_000_000_000),
        time_left: Some(Duration::from_millis(61_200)),
        skipped: 2,
        first_skipped: vec![
            DriveSkippedFile {
                path: "Forms/Survey".to_owned(),
                reason: "a Google Form cannot be exported".to_owned(),
            },
            DriveSkippedFile {
                path: "Звіт.pdf".to_owned(),
                reason: "a shortcut".to_owned(),
            },
        ],
    }
}

async fn start() -> (Realtime, Arc<TestImports>) {
    let imports = Arc::new(TestImports::default());
    let notifier: Arc<dyn DriveImportNotifier> = imports.clone();
    (Realtime::start_with_drive_imports(notifier).await, imports)
}

#[tokio::test]
async fn a_socket_hears_its_accounts_import_from_hello_on_without_subscribing() {
    // Arrange
    let (realtime, imports) = start().await;
    let mut client = realtime.connect().await;
    client.frame().await;

    // Act
    imports.notify(running(MEMBER_ACCOUNT));
    let progress = client.frame().await;
    imports.notify(DriveImportProgress {
        state: DriveRunState::Failed,
        failure: Some(DriveRunFailure::ReconnectNeeded),
        time_left: None,
        skipped: 0,
        first_skipped: Vec::new(),
        ..running(MEMBER_ACCOUNT)
    });
    let failed = client.frame().await;

    // Assert
    assert_eq!(imports.subscribers(), 1);
    assert_eq!(progress, vector("drive_import_running"));
    assert_eq!(failed, vector("drive_import_failed_reconnect"));
    realtime.stop().await;
}

#[tokio::test]
async fn another_accounts_import_is_not_pushed() {
    // Arrange
    let (realtime, imports) = start().await;
    let mut member = realtime.connect().await;
    let mut admin = Client::open(realtime.addr(), &admin_headers())
        .await
        .expect("the handshake succeeds");
    member.frame().await;
    admin.frame().await;

    // Act
    imports.notify(running(ADMIN_ACCOUNT));
    let admins = admin.frame().await;
    member.send(&ping(1)).await;
    let members_next = member.frame().await;

    // Assert
    assert_eq!(admins, vector("drive_import_running"));
    assert_eq!(members_next, [0x24, 1, 0, 0, 0]);
    realtime.stop().await;
}
