//! The server as the vault needs it: its own routes (`vault_http_api.md`) and the ordinary tree and transfer calls of
//! `sync-core`. The traits are the seam that the tests fill with a server that misbehaves; `BackupCore` with its
//! signed-in client is the one production implementation.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use mobile_backup::{BackupCore, SignedIn};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sync_core::{
    BoxFuture, CheckpointStore, DownloadSink, FileSource, HashCheckpoint, HttpSyncClient, Mapped,
    MemoryCheckpointStore, Method, ProgressSink, Request, SyncApi, SyncError, UploadRequest,
};
use sync_core_proto::{NodeKind, PageToken, RevisionRef, RevisionView};
use uuid::Uuid;

use crate::error::PhoneVaultError;

const VAULTS: &str = "/api/v1/vaults";

/// Whose vault it is. What the phone remembers is kept for this pair and never for an id the server names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountKey {
    pub server_url: String,
    /// The root folder of the account.
    pub root: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct ServedVault {
    pub id: Uuid,
    #[serde(rename = "root_node_id")]
    pub root: Uuid,
}

/// A file or folder of the vault as the server lists it, with a sealed name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VaultItem {
    pub node_id: Uuid,
    pub kind: NodeKind,
    pub name: String,
    pub current_revision: Option<Uuid>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    items: Vec<VaultItem>,
    next: Option<PageToken>,
}

/// An encrypted file on its way to the server.
#[derive(Clone)]
pub struct SealedFile {
    pub parent: Uuid,
    pub name: String,
    pub content: Arc<dyn FileSource>,
    pub client_meta: Value,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, PhoneVaultError>>;

/// The sign-in of the app.
pub trait Accounts: Send + Sync {
    /// The server of the signed-in account. Called before each step, so that a sign-out reaches the vault.
    fn server(&self) -> Answer<'_, Arc<dyn VaultServer>>;
}

pub trait VaultServer: Send + Sync {
    fn account(&self) -> &AccountKey;

    /// The account's one vault.
    fn find_vault(&self) -> Answer<'_, Option<ServedVault>>;

    fn create_vault(&self, root: Uuid, header: Vec<u8>) -> Answer<'_, Uuid>;

    fn header(&self, vault: Uuid) -> Answer<'_, Vec<u8>>;

    /// Ids only: nothing of what was typed goes with it.
    fn report_unlock_failure(&self, vault: Uuid) -> Answer<'_, ()>;

    /// The largest file a vault takes, in bytes of readable content.
    fn max_file_bytes(&self) -> Answer<'_, u64>;

    /// Every item of a folder.
    fn list(&self, folder: Uuid) -> Answer<'_, Vec<VaultItem>>;

    fn create_folder(&self, parent: Uuid, name: String) -> Answer<'_, Uuid>;

    fn rename(&self, node: Uuid, parent: Uuid, name: String) -> Answer<'_, ()>;

    /// `revision` is the one the person saw; `None` for a folder.
    fn delete(&self, node: Uuid, revision: Option<Uuid>) -> Answer<'_, ()>;

    fn revision(&self, revision: Uuid) -> Answer<'_, RevisionView>;

    fn upload(&self, file: SealedFile, progress: Arc<dyn ProgressSink>) -> Answer<'_, ()>;

    fn download(&self, revision: RevisionRef, sink: Arc<dyn DownloadSink>) -> Answer<'_, ()>;
}

impl Accounts for Arc<BackupCore> {
    fn server(&self) -> Answer<'_, Arc<dyn VaultServer>> {
        Box::pin(async move {
            let signed_in = self.signed_in().await?;
            Ok(Arc::new(Http {
                account: AccountKey {
                    server_url: signed_in.server_url().to_owned(),
                    root: signed_in.account_root(),
                },
                signed_in,
            }) as Arc<dyn VaultServer>)
        })
    }
}

struct Http {
    account: AccountKey,
    signed_in: SignedIn,
}

impl Http {
    fn client(&self) -> &HttpSyncClient {
        self.signed_in.client()
    }

    /// A session that the server refused is signed out, as when the backup meets it.
    fn refused(&self, error: SyncError) -> PhoneVaultError {
        match error {
            SyncError::Unauthorized | SyncError::CredentialUnavailable => {
                self.signed_in.refused(error).into()
            }
            other => other.into(),
        }
    }

    async fn send(
        &self,
        op: &'static str,
        method: Method,
        target: String,
        body: Option<Value>,
    ) -> Result<Bytes, PhoneVaultError> {
        let path = self.client().request_path();
        let request = Request {
            method,
            target,
            headers: body
                .iter()
                .map(|_| ("content-type".to_owned(), "application/json".to_owned()))
                .collect(),
            body: body.map_or_else(Bytes::new, |body| Bytes::from(body.to_string())),
            // A second send of a create whose answer was lost would be refused as a second vault.
            max_attempts: if method == Method::Get {
                path.default_attempts()
            } else {
                1
            },
        };
        let answer = path
            .send(op, request)
            .await
            .map_err(|mapped| match mapped {
                Mapped::Error(error) => self.refused(error),
                Mapped::Planner(_) => malformed(op),
            })?;
        Ok(answer.body)
    }

    async fn read<T: DeserializeOwned>(
        &self,
        op: &'static str,
        target: String,
    ) -> Result<T, PhoneVaultError> {
        parse(op, &self.send(op, Method::Get, target, None).await?)
    }
}

fn malformed(op: &'static str) -> PhoneVaultError {
    tracing::error!(op, "the server's answer is not what the vault expects");
    PhoneVaultError::Failed
}

fn parse<T: DeserializeOwned>(op: &'static str, body: &[u8]) -> Result<T, PhoneVaultError> {
    serde_json::from_slice(body).map_err(|_| malformed(op))
}

impl VaultServer for Http {
    fn account(&self) -> &AccountKey {
        &self.account
    }

    fn find_vault(&self) -> Answer<'_, Option<ServedVault>> {
        #[derive(Deserialize)]
        struct Vaults {
            items: Vec<ServedVault>,
        }
        Box::pin(async move {
            let vaults = self.read::<Vaults>("find_vault", VAULTS.to_owned()).await;
            let vaults = vaults.map_err(|error| match error {
                PhoneVaultError::NotFound => PhoneVaultError::NotOffered,
                other => other,
            })?;
            Ok(vaults.items.first().copied())
        })
    }

    fn create_vault(&self, root: Uuid, header: Vec<u8>) -> Answer<'_, Uuid> {
        #[derive(Deserialize)]
        struct Created {
            id: Uuid,
        }
        Box::pin(async move {
            let body = json!({ "root_node_id": root, "header": STANDARD.encode(header) });
            let op = "create_vault";
            let answer = self
                .send(op, Method::Post, VAULTS.to_owned(), Some(body))
                .await?;
            Ok(parse::<Created>(op, &answer)?.id)
        })
    }

    fn header(&self, vault: Uuid) -> Answer<'_, Vec<u8>> {
        #[derive(Deserialize)]
        struct Stored {
            header: String,
        }
        Box::pin(async move {
            let op = "vault_header";
            let stored: Stored = self.read(op, format!("{VAULTS}/{vault}")).await?;
            STANDARD.decode(stored.header).map_err(|_| malformed(op))
        })
    }

    fn report_unlock_failure(&self, vault: Uuid) -> Answer<'_, ()> {
        Box::pin(async move {
            let target = format!("{VAULTS}/{vault}/unlock-failures");
            self.send("report_unlock_failure", Method::Post, target, None)
                .await
                .map(drop)
        })
    }

    fn max_file_bytes(&self) -> Answer<'_, u64> {
        #[derive(Deserialize)]
        struct Info {
            max_vault_file_bytes: Option<u64>,
        }
        Box::pin(async move {
            let info: Info = self
                .read("vault_limit", "/api/v1/server-info".to_owned())
                .await?;
            Ok(info
                .max_vault_file_bytes
                .unwrap_or(vault_core::constants::DEFAULT_MAX_FILE_BYTES))
        })
    }

    fn list(&self, folder: Uuid) -> Answer<'_, Vec<VaultItem>> {
        Box::pin(async move {
            let mut items = Vec::new();
            let mut after: Option<PageToken> = None;
            loop {
                let target = sync_core::children_target(folder, after.as_ref());
                let page: Page = self.read("list_vault_folder", target).await?;
                // A page that is empty or repeats its token would keep the phone asking for ever.
                let stuck = page.items.is_empty() || page.next == after;
                items.extend(page.items);
                match page.next {
                    Some(_) if stuck => return Err(malformed("list_vault_folder")),
                    Some(next) => after = Some(next),
                    None => return Ok(items),
                }
            }
        })
    }

    fn create_folder(&self, parent: Uuid, name: String) -> Answer<'_, Uuid> {
        Box::pin(async move {
            let made = self.client().create_folder(parent, &name).await;
            Ok(made.map_err(|error| self.refused(error))?.node_id)
        })
    }

    fn rename(&self, node: Uuid, parent: Uuid, name: String) -> Answer<'_, ()> {
        Box::pin(async move {
            let renamed = self.client().move_node(node, parent, &name).await;
            renamed.map(drop).map_err(|error| self.refused(error))
        })
    }

    fn delete(&self, node: Uuid, revision: Option<Uuid>) -> Answer<'_, ()> {
        Box::pin(async move {
            let deleted = self.client().delete_node(node, revision).await;
            deleted.map_err(|error| self.refused(error))
        })
    }

    fn revision(&self, revision: Uuid) -> Answer<'_, RevisionView> {
        Box::pin(async move {
            let view = self.client().get_revision(revision).await;
            view.map_err(|error| self.refused(error))
        })
    }

    /// The same upload as that of every other large file, whatever the size: an encrypted file is never empty.
    fn upload(&self, file: SealedFile, progress: Arc<dyn ProgressSink>) -> Answer<'_, ()> {
        Box::pin(async move {
            let client_key = sc_ids::new_id(&sc_clock::SystemClock::new());
            let checkpoints: Arc<dyn CheckpointStore> = Arc::new(MemoryCheckpointStore::new());
            let checkpoint = HashCheckpoint {
                store: Arc::clone(&checkpoints),
                local_key: client_key.to_string(),
                commit_id: client_key,
            };
            let unseen = Arc::new(Unseen);
            let hashed = self
                .client()
                .hash_file(Arc::clone(&file.content), None, unseen, checkpoint)
                .await
                .map_err(|error| self.refused(error))?;
            let request = UploadRequest {
                local_key: client_key.to_string(),
                parent: file.parent,
                name: file.name,
                source: file.content,
                hashed,
                base_revision: None,
                client_key,
                // It would stand readable beside encrypted content (owner decision D24).
                client_mtime: None,
                client_meta: Some(file.client_meta),
                import_hint: false,
            };
            let sent = self.client().upload(request, checkpoints, progress).await;
            sent.map(drop).map_err(|error| self.refused(error))
        })
    }

    fn download(&self, revision: RevisionRef, sink: Arc<dyn DownloadSink>) -> Answer<'_, ()> {
        Box::pin(async move {
            let fetched = self.client().download(&revision, sink, 0).await;
            fetched.map(drop).map_err(|error| self.refused(error))
        })
    }
}

struct Unseen;

impl ProgressSink for Unseen {
    fn on_progress(&self, _done: u64, _total: u64) {}
}
