//! [`SecretSealer`] over the master keyring: another component's small secret (a person's Google refresh token,
//! AZ-4722) sealed at rest under the current master key, one XChaCha20-Poly1305 call each way.

use std::io::ErrorKind;

use contracts::{BlobError, SealedSecret, SecretSealer};
use sc_observability::log_error;
use zeroize::Zeroizing;

use super::MasterKeyring;
use crate::error::{BlobIds, blob_error_from_unwrap, blob_io_failure};

/// Put before the caller's `aad`: a sealed secret never opens as a blob's wrapped data key, whose AAD is the bare
/// 16-byte blob id, and a wrapped data key never opens as a secret.
const SECRET_AAD_LABEL: &[u8] = b"sunnycloud.sealed-secret.v1\0";

fn labelled(aad: &[u8]) -> Vec<u8> {
    [SECRET_AAD_LABEL, aad].concat()
}

impl SecretSealer for MasterKeyring {
    fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Result<SealedSecret, BlobError> {
        let ring = self.loaded().ok_or(BlobError::KeyUnavailable)?;
        let (master_key_id, secret) = ring.current().ok_or(BlobError::KeyUnavailable)?;
        let bytes = secret
            .seal(&labelled(aad), plaintext)
            .map_err(|_| blob_io_failure(ErrorKind::Other, BlobIds::default()))?;
        Ok(SealedSecret {
            bytes,
            master_key_id,
        })
    }

    fn open(&self, aad: &[u8], sealed: &SealedSecret) -> Result<Zeroizing<Vec<u8>>, BlobError> {
        let ring = self.loaded();
        let Some(secret) = ring
            .as_deref()
            .and_then(|ring| ring.get(sealed.master_key_id))
        else {
            log_error!("sealed secret refused: master key id not held");
            return Err(BlobError::KeyUnavailable);
        };
        secret.open(&labelled(aad), &sealed.bytes).map_err(|error| {
            log_error!("sealed secret did not open");
            blob_error_from_unwrap(error)
        })
    }
}
