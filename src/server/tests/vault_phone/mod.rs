//! The library of the phones (`mobile_vault`) against the real server: its sign-in, its client over TLS and its vault
//! routes. Its rules are tested in the crate, with a server that misbehaves.

#[path = "../../../components/11_http_api/tests/it/identity/tls_terminator.rs"]
mod tls_terminator;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use mobile_vault::mobile_backup::{
    BackupCore, CheckpointDb, Connector, ServerTrust, SessionApi, SessionStore, SessionStoreError,
    StoredSession, TrustError, TrustStore,
};
use mobile_vault::{PhoneVault, PhoneVaultError, VaultEntry, VaultState};
use sc_config::Secret;
use sync_core::{
    BoxFuture, ConnectError, Credential, CredentialProvider, DownloadSink, FileIdentity,
    FileSource, HttpSyncClient, ProgressSink, SyncConfig,
};
use uuid::Uuid;

use self::tls_terminator::{Terminator, client_config};
use crate::pipeline_support::{Pipeline, content};

const PASSPHRASE: &str = "seven quiet herons cross the frozen lake";
const MIB: usize = 1024 * 1024;

/// The app's side of the library: the stored sign-in, the trust store and the folders of one phone.
struct Host {
    session: Mutex<Option<StoredSession>>,
    ca: rustls::pki_types::CertificateDer<'static>,
}

impl SessionStore for Host {
    fn load(&self) -> Result<Option<StoredSession>, SessionStoreError> {
        Ok(self.session.lock().expect("session").clone())
    }

    fn save(&self, session: StoredSession) -> Result<(), SessionStoreError> {
        *self.session.lock().expect("session") = Some(session);
        Ok(())
    }

    fn clear(&self) -> Result<(), SessionStoreError> {
        *self.session.lock().expect("session") = None;
        Ok(())
    }
}

impl TrustStore for Host {
    fn trust_of(&self, _host: String, _chain: Vec<Vec<u8>>) -> Result<ServerTrust, TrustError> {
        Ok(ServerTrust::System)
    }
}

/// `HttpConnector` that also trusts the CA of this run.
impl Connector for Host {
    fn connect(
        &self,
        config: SyncConfig,
        credentials: Arc<dyn CredentialProvider>,
    ) -> BoxFuture<'_, Result<Arc<dyn SessionApi>, ConnectError>> {
        Box::pin(async move {
            let config = client_config(config.server_url, "android");
            let roots = vec![self.ca.clone()];
            let (client, _) =
                HttpSyncClient::connect_with_roots(config, credentials, roots).await?;
            Ok(Arc::new(client) as Arc<dyn SessionApi>)
        })
    }
}

/// A phone of the pipeline's account, with its files in `directory`.
fn phone(p: &Pipeline, tls: &Terminator, directory: &Path) -> Arc<PhoneVault> {
    let session = StoredSession {
        server_url: format!("https://{}", tls.addr),
        device_label: "Phone".to_owned(),
        credential: Credential {
            access: Secret::new(p.account.token.clone()),
            refresh: None,
        },
    };
    let host = Arc::new(Host {
        session: Mutex::new(Some(session)),
        ca: tls.ca.clone(),
    });
    let db = Arc::new(CheckpointDb::new(directory.join("checkpoint.db")));
    let core = BackupCore::with_connector(
        db,
        "1.0.0".to_owned(),
        Arc::clone(&host) as _,
        Arc::clone(&host) as _,
        host,
    );
    PhoneVault::new(core, directory.join("vault").display().to_string())
}

struct HostFile(Vec<u8>);

impl FileSource for HostFile {
    fn len(&self) -> std::io::Result<u64> {
        Ok(self.0.len() as u64)
    }

    fn read_at(&self, offset: u64, len: u32) -> std::io::Result<Bytes> {
        let rest = &self.0[usize::try_from(offset).expect("a test file")..];
        Ok(Bytes::copy_from_slice(
            &rest[..rest.len().min(len as usize)],
        ))
    }

    fn identity(&self) -> std::io::Result<FileIdentity> {
        Ok(FileIdentity {
            size: self.len()?,
            mtime_ns: 1,
        })
    }
}

/// The file the person saves to, and whether it was reported whole.
#[derive(Default)]
struct Saved(Mutex<(Vec<u8>, Option<bool>)>);

impl DownloadSink for Saved {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> std::io::Result<()> {
        let mut saved = self.0.lock().expect("saved");
        assert_eq!(offset, saved.0.len() as u64);
        saved.0.extend_from_slice(&bytes);
        Ok(())
    }

    fn finish(&self, verified: bool) -> std::io::Result<()> {
        self.0.lock().expect("saved").1 = Some(verified);
        Ok(())
    }
}

struct Silent;

impl ProgressSink for Silent {
    fn on_progress(&self, _done: u64, _total: u64) {}
}

async fn add(phone: &PhoneVault, folder: Uuid, name: &str, bytes: &[u8]) {
    let file = Arc::new(HostFile(bytes.to_vec()));
    phone
        .add(folder, name.to_owned(), file, Arc::new(Silent))
        .await
        .expect(name);
}

async fn saved(phone: &PhoneVault, entry: &VaultEntry) -> (Vec<u8>, Option<bool>) {
    let target = Arc::new(Saved::default());
    phone
        .save(entry.clone(), Arc::clone(&target) as _, Arc::new(Silent))
        .await
        .expect("a file of the vault");
    let saved = target.0.lock().expect("saved");
    saved.clone()
}

/// The files under `directory` that hold one of `secrets`.
fn files_holding(directory: &Path, secrets: &[&[u8]]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(directory).expect("a folder of the phone") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            found.extend(files_holding(&path, secrets));
            continue;
        }
        let bytes = std::fs::read(&path).expect("a file of the phone");
        let holds = |secret: &&[u8]| bytes.windows(secret.len()).any(|part| part == *secret);
        if secrets.iter().any(holds) {
            found.push(path);
        }
    }
    found
}

fn names(entries: &[VaultEntry]) -> Vec<&str> {
    let named = entries.iter().filter_map(|entry| entry.name.as_deref());
    named.collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn two_phones_share_a_vault_through_the_real_server() {
    // Arrange: one phone makes the vault, the other never saw it.
    let p = Pipeline::start(&[]).await;
    let tls = Terminator::start(p.stack.ports.public).await;
    let (dir_a, dir_b) = (tempfile::tempdir(), tempfile::tempdir());
    let (dir_a, dir_b) = (dir_a.expect("a folder"), dir_b.expect("a folder"));
    let a = phone(&p, &tls, dir_a.path());
    let b = phone(&p, &tls, dir_b.path());
    let scan = content(1, 9 * MIB + 17);
    let note = content(2, 300);

    // Act
    let before = a.state().await;
    let recovery_key = a
        .create(PASSPHRASE.to_owned(), "Papers".to_owned())
        .await
        .expect("a strong passphrase");
    let Ok(VaultState::Open { root }) = a.state().await else {
        panic!("a new vault is open");
    };
    let folder = a
        .create_folder(root, "Tax papers".to_owned())
        .await
        .expect("a folder");
    add(&a, folder, "Scan.pdf", &scan).await;
    add(&a, folder, "Note.txt", &note).await;
    add(&a, folder, "Empty.txt", b"").await;

    // Assert
    assert!(matches!(before, Ok(VaultState::None { .. })));
    for secret in [
        "Scan.pdf",
        "Note.txt",
        "Tax papers",
        PASSPHRASE,
        &recovery_key,
    ] {
        assert_eq!(p.stack.rows_containing(secret).await, [""; 0], "{secret}");
    }

    // Act
    let locked = b.state().await;
    let wrong = b.unlock("not the passphrase at all".to_owned()).await;
    let opened = b.unlock(PASSPHRASE.to_owned()).await;
    let listed = b.list(folder).await.expect("the folder");

    // Assert
    assert_eq!(locked, Ok(VaultState::Locked));
    assert_eq!(wrong, Err(PhoneVaultError::WrongPassphrase));
    assert_eq!(opened, Ok(root));
    assert_eq!(names(&listed), ["Empty.txt", "Note.txt", "Scan.pdf"]);
    for (entry, original) in listed.iter().zip([&b""[..], &note, &scan]) {
        let (bytes, whole) = saved(&b, entry).await;
        assert!(bytes == original, "{:?}", entry.name);
        assert_eq!(whole, Some(true));
    }

    // Act: changes of one phone reach the other.
    b.rename(listed[2].clone(), "Passport.pdf".to_owned())
        .await
        .expect("a free name");
    b.delete(listed[1].clone()).await.expect("the file it saw");
    b.lock();
    let after = a.list(folder).await.expect("the folder");
    let (bytes, _) = saved(&a, &after[1]).await;
    let reopened = b.unlock_with_recovery(recovery_key.clone()).await;

    // Assert
    assert_eq!(names(&after), ["Empty.txt", "Passport.pdf"]);
    assert!(bytes == scan, "a renamed file opens");
    assert_eq!(reopened, Ok(root));
    let secrets = [
        PASSPHRASE.as_bytes(),
        recovery_key.as_bytes(),
        b"Scan.pdf",
        b"Tax papers",
        &scan[..32],
    ];
    for directory in [dir_a.path(), dir_b.path()] {
        let found = files_holding(directory, &secrets);
        assert!(found.is_empty(), "{found:?}");
        assert!(
            directory.join("vault").is_dir(),
            "the search looks at the vault's files"
        );
    }
    p.finish().await;
}
