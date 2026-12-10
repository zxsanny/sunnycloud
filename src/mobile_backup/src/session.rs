//! The signed-in session of the app (17 §5 Token lifecycle). The host keeps one record: the tokens with the address
//! that issued them, so a token can never be sent to another server. The core reaches it only through
//! [`SessionKeeper`], which ties every connected client to the sign-in it was made for: a rotation or a refusal that
//! arrives after a sign-out, or after a new sign-in, changes nothing.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sc_config::Secret;
use sync_core::{Credential, CredentialProvider, CredentialUnavailable, PersistFailed};
use thiserror::Error;
#[cfg(feature = "uniffi")]
use tracing::error;

use crate::error::BackupError;

/// What the host stores for the signed-in user, always as one value.
#[derive(Clone)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct StoredSession {
    /// The address the tokens belong to.
    pub server_url: String,
    /// The folder of this phone under `Camera Uploads`, chosen at sign-in.
    pub device_label: String,
    pub credential: Credential,
}

/// The host could not read, write or remove the record. An exception of Kotlin or Swift arrives as this value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
pub enum SessionStoreError {
    #[error("session store failed")]
    Failed,
}

#[cfg(feature = "uniffi")]
impl From<uniffi::UnexpectedUniFFICallbackError> for SessionStoreError {
    /// The foreign exception text may hold a stored value, so only the fact is logged.
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        error!("the session store threw an unexpected exception");
        Self::Failed
    }
}

/// The host's credential store (Android `TokenVault`, iOS Keychain).
#[cfg_attr(feature = "uniffi", uniffi::export(with_foreign))]
pub trait SessionStore: Send + Sync {
    /// `None` when nobody is signed in. Called before every request, so it must be cheap.
    fn load(&self) -> Result<Option<StoredSession>, SessionStoreError>;

    /// Replaces the record and returns only after it is durably stored: the new access token is used right after.
    fn save(&self, session: StoredSession) -> Result<(), SessionStoreError>;

    fn clear(&self) -> Result<(), SessionStoreError>;
}

impl From<SessionStoreError> for BackupError {
    fn from(_: SessionStoreError) -> Self {
        Self::SessionStoreUnavailable
    }
}

/// The store plus the number of the current sign-in. Every access holds the lock, so a check and the write that
/// depends on it are one step.
pub(crate) struct SessionKeeper {
    store: Arc<dyn SessionStore>,
    sign_in: Mutex<u64>,
}

impl SessionKeeper {
    pub(crate) fn new(store: Arc<dyn SessionStore>) -> Arc<Self> {
        Arc::new(Self {
            store,
            sign_in: Mutex::new(0),
        })
    }

    fn lock(&self) -> MutexGuard<'_, u64> {
        self.sign_in.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The stored session and the credentials a client for it uses.
    pub(crate) fn open(
        self: &Arc<Self>,
    ) -> Result<(StoredSession, Arc<SessionCredentials>), BackupError> {
        let sign_in = self.lock();
        let session = self.store.load()?.ok_or(BackupError::NotSignedIn)?;
        let credentials = SessionCredentials {
            keeper: Arc::clone(self),
            sign_in: *sign_in,
        };
        Ok((session, Arc::new(credentials)))
    }

    /// Stores a new sign-in; clients of the one before lose their credentials.
    pub(crate) fn start(&self, session: StoredSession) -> Result<(), BackupError> {
        let mut sign_in = self.lock();
        *sign_in += 1;
        Ok(self.store.save(session)?)
    }

    /// Signs out, whoever is signed in.
    pub(crate) fn end(&self) -> Result<(), BackupError> {
        let mut sign_in = self.lock();
        *sign_in += 1;
        Ok(self.store.clear()?)
    }
}

/// The credentials of one sign-in. They stop working when it ends.
pub(crate) struct SessionCredentials {
    keeper: Arc<SessionKeeper>,
    sign_in: u64,
}

impl SessionCredentials {
    /// The server refused this session: the store is cleared, unless another sign-in took its place meanwhile.
    pub(crate) fn rejected(&self) -> Result<(), BackupError> {
        let mut sign_in = self.keeper.lock();
        if *sign_in != self.sign_in {
            return Ok(());
        }
        *sign_in += 1;
        Ok(self.keeper.store.clear()?)
    }
}

impl CredentialProvider for SessionCredentials {
    fn bearer(&self) -> Result<Credential, CredentialUnavailable> {
        let sign_in = self.keeper.lock();
        if *sign_in != self.sign_in {
            return Err(CredentialUnavailable);
        }
        match self.keeper.store.load() {
            Ok(Some(session)) => Ok(session.credential),
            Ok(None) | Err(_) => Err(CredentialUnavailable),
        }
    }

    fn on_rotated(
        &self,
        access: Secret<String>,
        refresh: Secret<String>,
    ) -> Result<(), PersistFailed> {
        let sign_in = self.keeper.lock();
        if *sign_in != self.sign_in {
            return Err(PersistFailed);
        }
        let Ok(Some(session)) = self.keeper.store.load() else {
            return Err(PersistFailed);
        };
        let rotated = StoredSession {
            credential: Credential {
                access,
                refresh: Some(refresh),
            },
            ..session
        };
        self.keeper.store.save(rotated).map_err(|_| PersistFailed)
    }
}
