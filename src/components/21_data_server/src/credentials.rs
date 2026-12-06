//! The data server's own credentials folder (D9, D11): the private seed of its key pair (`recipient_seed`, 32 bytes),
//! and after the join its id (`data_server_id`) and token (`token`). Owner-only: the folder 0700 when created here,
//! every file 0600, each written to a temporary name, synced and renamed (`owner_files`).
//!
//! Setup (`DataServerRun::join`, AZ-4521): [`DataServerCredentials::make_key_pair`] keeps a new seed and returns the
//! public key, the link sends it with the join code (AZ-4516), then [`DataServerCredentials::keep_enrolment`] keeps
//! the answer. The seed is written before the join, so a cut after the main server enrolled the key cannot lose the
//! key the bundles are sealed to. A new key pair removes the id and the token of an earlier enrolment.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use contracts::{
    DataServerPublicKey, DataServerRunError, Enrolled, KeyringTransfer, RecipientSecret,
};
use sc_ids::RawToken;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{credential, fault, owner_files};

const SEED: &str = "recipient_seed";
const ID: &str = "data_server_id";
const TOKEN: &str = "token";

pub struct DataServerCredentials {
    folder: PathBuf,
    transfer: Arc<dyn KeyringTransfer>,
}

impl DataServerCredentials {
    /// `folder` is readable by this server's account only; `transfer` is its keyring (04), which makes the pair.
    pub fn new(folder: PathBuf, transfer: Arc<dyn KeyringTransfer>) -> Self {
        DataServerCredentials { folder, transfer }
    }

    /// A new key pair: keeps the seed, forgets an earlier enrolment, returns the public key for the join.
    pub async fn make_key_pair(&self) -> Result<DataServerPublicKey, DataServerRunError> {
        let (secret, public) = self
            .transfer
            .new_recipient()
            .map_err(|error| unexpected("key pair not made", error))?;
        self.in_folder(move |folder| {
            owner_files::create_folder(folder)?;
            owner_files::remove(folder, TOKEN)?;
            owner_files::remove(folder, ID)?;
            owner_files::write_file(folder, SEED, secret.0.as_slice())
        })
        .await
        .map_err(|error| unexpected("key pair not kept", error))?;
        Ok(DataServerPublicKey(public))
    }

    /// Keeps the id and the token the join answered.
    pub async fn keep_enrolment(&self, enrolled: &Enrolled) -> Result<(), DataServerRunError> {
        let id = enrolled.id.to_string();
        let token = Zeroizing::new(enrolled.token.expose().as_bytes().to_vec());
        self.in_folder(move |folder| {
            owner_files::write_file(folder, TOKEN, &token)?;
            owner_files::write_file(folder, ID, id.as_bytes())
        })
        .await
        .map_err(|error| unexpected("enrolment not kept", error))
    }

    /// The private seed, `None` before the first key pair.
    pub async fn secret(&self) -> Result<Option<RecipientSecret>, DataServerRunError> {
        let bytes = self.read(SEED).await?;
        bytes
            .map(|bytes| {
                <[u8; 32]>::try_from(bytes.as_slice())
                    .map(|seed| RecipientSecret(Zeroizing::new(seed)))
                    .map_err(|_| {
                        DataServerRunError::Unexpected(fault::event("seed malformed", None))
                    })
            })
            .transpose()
    }

    /// The id and the token, `None` before the join.
    pub async fn enrolment(&self) -> Result<Option<(Uuid, RawToken)>, DataServerRunError> {
        let (Some(id), Some(token)) = (self.read(ID).await?, self.read(TOKEN).await?) else {
            return Ok(None);
        };
        let malformed =
            || DataServerRunError::Unexpected(fault::event("enrolment malformed", None));
        let id = std::str::from_utf8(&id)
            .ok()
            .and_then(|text| Uuid::parse_str(text.trim()).ok())
            .ok_or_else(malformed)?;
        let token = String::from_utf8(token.to_vec()).map_err(|_| malformed())?;
        Ok(Some((id, credential::presented(token))))
    }

    async fn read(
        &self,
        name: &'static str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, DataServerRunError> {
        self.in_folder(move |folder| {
            owner_files::read(folder, name).map(|bytes| bytes.map(Zeroizing::new))
        })
        .await
        .map_err(|error| unexpected("credentials not read", error))
    }

    /// Runs `work` on the folder on the blocking pool.
    async fn in_folder<T, F>(&self, work: F) -> std::io::Result<T>
    where
        F: FnOnce(&Path) -> std::io::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let folder = self.folder.clone();
        tokio::task::spawn_blocking(move || work(&folder))
            .await
            .map_err(std::io::Error::other)?
    }
}

fn unexpected<E>(what: &'static str, error: E) -> DataServerRunError
where
    E: std::error::Error + Send + Sync + 'static,
{
    DataServerRunError::Unexpected(fault::caused(what, None, error))
}
