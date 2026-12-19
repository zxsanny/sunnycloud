use alloc::boxed::Box;

use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

use crate::{RandomSource, VaultError};

pub(crate) const KEY_LEN: usize = 32;
pub(crate) const MAC_LEN: usize = 32;
pub(crate) const NONCE_LEN: usize = 24;
pub(crate) const TAG_LEN: usize = 16;
/// What a sealed value adds to its plaintext: the nonce before it and the tag after it.
pub(crate) const SEAL_OVERHEAD: usize = NONCE_LEN + TAG_LEN;

/// The deepest operation, `create_vault`, uses about 40 KiB of stack (measured in an unoptimised build).
const STACK_WIPE_LEN: usize = 64 * 1024;

/// 32 bytes of key material. They live on the heap, so moving a `Key` copies no key bytes, and are wiped on drop.
/// The type has no `Debug`, no `Clone` and no `==`.
pub(crate) struct Key(Box<[u8; KEY_LEN]>);

impl Key {
    pub(crate) fn zeroed() -> Self {
        Self(Box::new([0; KEY_LEN]))
    }

    pub(crate) fn random(source: &mut dyn RandomSource) -> Result<Self, VaultError> {
        let mut key = Self::zeroed();
        source.fill(key.bytes_mut())?;
        Ok(key)
    }

    /// `derive_key(context, self)` of `vault_format.md`: BLAKE3 in its key-derivation mode.
    pub(crate) fn derive(&self, context: &str) -> Self {
        let mut hasher = blake3::Hasher::new_derive_key(context);
        hasher.update(self.bytes());
        let mut key = Self::zeroed();
        let mut output = hasher.finalize_xof();
        output.fill(key.bytes_mut());
        output.zeroize();
        hasher.zeroize();
        key
    }

    /// `keyed(self, message)` of `vault_format.md`: BLAKE3 in its keyed mode.
    pub(crate) fn mac(&self, message: &[u8]) -> Mac {
        let mut hasher = blake3::Hasher::new_keyed(self.bytes());
        hasher.update(message);
        let mac = Mac(*hasher.finalize().as_bytes());
        hasher.zeroize();
        mac
    }

    pub(crate) fn bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Whether two keys are the same, in constant time.
    #[cfg(feature = "passphrase-policy")]
    pub(crate) fn same_as(&self, other: &Key) -> bool {
        self.0[..].ct_eq(&other.0[..]).into()
    }

    pub(crate) fn bytes_mut(&mut self) -> &mut [u8; KEY_LEN] {
        &mut self.0
    }
}

/// What [`Key::mac`] gives. It has no `==`: whether a received value matches must not show in the time it takes.
pub(crate) struct Mac([u8; MAC_LEN]);

impl Mac {
    /// Whether `received` is this value, or its first `N` bytes, in constant time.
    pub(crate) fn matches<const N: usize>(&self, received: &[u8; N]) -> bool {
        self.0[..N].ct_eq(received).into()
    }

    #[cfg(feature = "passphrase-policy")]
    pub(crate) fn bytes(&self) -> &[u8; MAC_LEN] {
        &self.0
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Runs `work`, then overwrites the stack it used. The ciphers work on keys there, and a value that is moved or
/// returned leaves its old bytes behind, where wiping on drop does not reach them.
pub(crate) fn on_wiped_stack<T>(work: impl FnOnce() -> T) -> T {
    // Not inlined: a stack frame of its own, below this one, for everything that `work` does.
    #[inline(never)]
    fn apart<T>(work: impl FnOnce() -> T) -> T {
        work()
    }

    #[inline(never)]
    fn wipe() {
        let mut stack = [0u8; STACK_WIPE_LEN];
        stack.zeroize();
    }

    let result = apart(work);
    wipe();
    result
}

/// Random bytes that are not secret: ids, salts and nonces.
pub(crate) fn random<const N: usize>(source: &mut dyn RandomSource) -> Result<[u8; N], VaultError> {
    let mut bytes = [0; N];
    source.fill(&mut bytes)?;
    Ok(bytes)
}

/// XChaCha20-Poly1305 over `plaintext`, as `N` = [`SEAL_OVERHEAD`] + plaintext bytes: nonce, ciphertext, tag.
pub(crate) fn seal<const N: usize>(
    key: &Key,
    nonce: &[u8; NONCE_LEN],
    associated_data: &[u8],
    plaintext: &[u8],
) -> [u8; N] {
    let mut sealed = [0; N];
    let (head, rest) = sealed.split_at_mut(NONCE_LEN);
    let (body, tail) = rest.split_at_mut(plaintext.len());
    head.copy_from_slice(nonce);
    body.copy_from_slice(plaintext);
    let tag = XChaCha20Poly1305::new(key.bytes().into())
        .encrypt_inout_detached(&XNonce::from(*nonce), associated_data, body.into())
        .expect("a wrapped key or a vault name is far below the cipher's length limit");
    tail.copy_from_slice(&tag);
    sealed
}

/// Opens a value made by [`seal`] into `plaintext`. `None` when key, associated data or any byte differs; then
/// `plaintext` holds no decrypted byte.
pub(crate) fn open(
    key: &Key,
    associated_data: &[u8],
    sealed: &[u8],
    plaintext: &mut [u8],
) -> Option<()> {
    let (nonce, rest) = sealed.split_first_chunk::<NONCE_LEN>()?;
    let (body, tag) = rest.split_last_chunk::<TAG_LEN>()?;
    if body.len() != plaintext.len() {
        return None;
    }
    plaintext.copy_from_slice(body);
    XChaCha20Poly1305::new(key.bytes().into())
        .decrypt_inout_detached(
            &XNonce::from(*nonce),
            associated_data,
            plaintext.into(),
            &(*tag).into(),
        )
        .ok()
}
