//! The sealed ring of `KeyringTransfer` (D17): HPKE (RFC 9180) base mode with X-Wing (ML-KEM-768 + X25519),
//! HKDF-SHA256 and ChaCha20Poly1305.
//!
//! Sealed bytes: suite id (one byte) || encapsulated key (1,120 bytes) || ciphertext. The suite id is the AAD; the
//! HPKE `info` is the fixed label || data server id (16 bytes) || bundle version (i64, big endian) (D19), so none of
//! them can be changed, and a bundle cannot be opened for another data server or version, without the open failing.
//!
//! Plaintext (format 2): magic `SCKR`, version byte `2`, current id (i16, big endian), key count (u16, big endian),
//! then per key `id (i16, big endian) || 32 key bytes`, then the key check file length (u32, big endian) and the key
//! check file, then the caller's `extra` bytes to the end.

use std::collections::BTreeMap;

use contracts::{
    KeyTransferError, RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret, SealContext, SealedRing,
};
use hpke::aead::ChaCha20Poly1305;
use hpke::kdf::HkdfSha256;
use hpke::kem::XWingRejectNonContrib;
use hpke::{Deserializable, Kem, OpModeR, OpModeS, Serializable};
use zeroize::Zeroizing;

use super::keycheck::KeyCheck;
use super::ring::KeyRing;
use super::secret::{MASTER_KEY_LEN, MasterSecret};
use crate::error::{BlobIds, event_fault};

type SuiteKem = XWingRejectNonContrib;
type PrivateKey = <SuiteKem as Kem>::PrivateKey;
type PublicKey = <SuiteKem as Kem>::PublicKey;
type EncappedKey = <SuiteKem as Kem>::EncappedKey;

const SUITE_ID: u8 = 1;
const LABEL: &[u8] = b"sunnycloud key ring transfer v2";
const INFO_LEN: usize = LABEL.len() + 16 + 8;
const MAGIC: &[u8; 4] = b"SCKR";
const VERSION: u8 = 2;
const CHECK_LEN_LEN: usize = 4;
const ID_LEN: usize = 2;
const HEADER_LEN: usize = MAGIC.len() + 1 + ID_LEN + 2;
const ENTRY_LEN: usize = ID_LEN + MASTER_KEY_LEN;

/// A ring as it came out of a sealed ring: the keys with the current id, the sender's key check file, which every
/// key verified against, and the caller's bytes.
pub(crate) struct OpenedRing {
    pub ring: KeyRing,
    pub check: KeyCheck,
    pub extra: Zeroizing<Vec<u8>>,
}

/// A new key pair for a data server: the 32-byte X-Wing seed and its public key. The seed comes from the operating
/// system's generator; a failure there is `Unexpected`.
pub(crate) fn new_recipient()
-> Result<(RecipientSecret, [u8; RECIPIENT_PUBLIC_KEY_LEN]), KeyTransferError> {
    let mut seed = Zeroizing::new([0_u8; 32]);
    getrandom::fill(seed.as_mut_slice())
        .map_err(|_| unexpected("system randomness unavailable"))?;
    let secret = RecipientSecret(seed);
    let private = private_key(&secret).map_err(|_| unexpected("recipient seed refused"))?;
    let public = SuiteKem::sk_to_pk(&private).to_bytes().into();
    Ok((secret, public))
}

/// Whether the KEM accepts `public` as an X-Wing public key (its ML-KEM-768 part passes the FIPS 203 modulus check).
pub(crate) fn check_recipient(public: &[u8; RECIPIENT_PUBLIC_KEY_LEN]) -> bool {
    PublicKey::from_bytes(public).is_ok()
}

/// Seals `ring`, the key check file and `extra` to `recipient`, bound to `context`. A public key the KEM refuses is
/// `Unexpected`.
pub(crate) fn seal(
    ring: &KeyRing,
    check: &KeyCheck,
    extra: &[u8],
    recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
    context: &SealContext,
) -> Result<SealedRing, KeyTransferError> {
    let public =
        PublicKey::from_bytes(recipient).map_err(|_| unexpected("recipient public key refused"))?;
    let plaintext = encode(ring, check, extra)?;
    let (encapped, ciphertext) = hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, SuiteKem>(
        &OpModeS::Base,
        &public,
        &info(context),
        &plaintext,
        &[SUITE_ID],
    )
    .map_err(|_| unexpected("ring seal failed"))?;
    let mut sealed = Vec::with_capacity(1 + EncappedKey::size() + ciphertext.len());
    sealed.push(SUITE_ID);
    sealed.extend_from_slice(&encapped.to_bytes());
    sealed.extend_from_slice(&ciphertext);
    Ok(SealedRing(sealed))
}

/// Opens and checks a sealed ring. Another suite, another recipient, another data server id or version, damaged
/// bytes, a malformed plaintext and a key the enclosed key check file does not verify are all `Rejected`.
pub(crate) fn open(
    sealed: &SealedRing,
    recipient: &RecipientSecret,
    context: &SealContext,
) -> Result<OpenedRing, KeyTransferError> {
    let (suite, rest) = sealed.0.split_first().ok_or(KeyTransferError::Rejected)?;
    if *suite != SUITE_ID || rest.len() < EncappedKey::size() {
        return Err(KeyTransferError::Rejected);
    }
    let (encapped, ciphertext) = rest.split_at(EncappedKey::size());
    let encapped = EncappedKey::from_bytes(encapped).map_err(|_| KeyTransferError::Rejected)?;
    let private = private_key(recipient).map_err(|_| KeyTransferError::Rejected)?;
    let plaintext = Zeroizing::new(
        hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, SuiteKem>(
            &OpModeR::Base,
            &private,
            &encapped,
            &info(context),
            ciphertext,
            &[SUITE_ID],
        )
        .map_err(|_| KeyTransferError::Rejected)?,
    );
    let opened = decode(&plaintext).ok_or(KeyTransferError::Rejected)?;
    let consistent = opened
        .ring
        .iter()
        .all(|(id, secret)| opened.check.verify(id, secret) == Some(true));
    if !consistent {
        return Err(KeyTransferError::Rejected);
    }
    Ok(opened)
}

/// The fixed label, the data server id and the version (D19).
fn info(context: &SealContext) -> [u8; INFO_LEN] {
    let mut info = [0_u8; INFO_LEN];
    let (label, rest) = info.split_at_mut(LABEL.len());
    let (id, version) = rest.split_at_mut(16);
    label.copy_from_slice(LABEL);
    id.copy_from_slice(context.data_server_id.as_bytes());
    version.copy_from_slice(&context.version.to_be_bytes());
    info
}

fn private_key(secret: &RecipientSecret) -> Result<PrivateKey, hpke::HpkeError> {
    PrivateKey::from_bytes(secret.0.as_slice())
}

fn unexpected(what: &'static str) -> KeyTransferError {
    KeyTransferError::Unexpected(event_fault(what, BlobIds::default()))
}

fn encode(
    ring: &KeyRing,
    check: &KeyCheck,
    extra: &[u8],
) -> Result<Zeroizing<Vec<u8>>, KeyTransferError> {
    let (current, _) = ring
        .current()
        .ok_or_else(|| unexpected("ring has no current key"))?;
    let keys: Vec<(i16, &MasterSecret)> = ring.iter().collect();
    let count = u16::try_from(keys.len()).map_err(|_| unexpected("ring too large"))?;
    let check = check.encode();
    let check_len = u32::try_from(check.len()).map_err(|_| unexpected("key check too large"))?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(
        HEADER_LEN + keys.len() * ENTRY_LEN + CHECK_LEN_LEN + check.len() + extra.len(),
    ));
    bytes.extend_from_slice(MAGIC);
    bytes.push(VERSION);
    bytes.extend_from_slice(&current.to_be_bytes());
    bytes.extend_from_slice(&count.to_be_bytes());
    for (id, secret) in keys {
        bytes.extend_from_slice(&id.to_be_bytes());
        bytes.extend_from_slice(secret.as_bytes());
    }
    bytes.extend_from_slice(&check_len.to_be_bytes());
    bytes.extend_from_slice(&check);
    bytes.extend_from_slice(extra);
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Option<OpenedRing> {
    let body = bytes
        .strip_prefix(MAGIC.as_slice())?
        .strip_prefix(&[VERSION])?;
    let (current, body) = body.split_first_chunk::<ID_LEN>()?;
    let (count, body) = body.split_first_chunk::<2>()?;
    let count = usize::from(u16::from_be_bytes(*count));
    let (entries, body) = body.split_at_checked(count.checked_mul(ENTRY_LEN)?)?;
    let (check_len, body) = body.split_first_chunk::<CHECK_LEN_LEN>()?;
    let check_len = usize::try_from(u32::from_be_bytes(*check_len)).ok()?;
    let (check, extra) = body.split_at_checked(check_len)?;
    let mut keys = BTreeMap::new();
    for entry in entries.as_chunks::<ENTRY_LEN>().0 {
        let (id, key) = entry.split_first_chunk::<ID_LEN>()?;
        let id = i16::from_be_bytes(*id);
        let secret = MasterSecret::from_slice(key).ok()?;
        if id <= 0 || keys.insert(id, secret).is_some() {
            return None;
        }
    }
    let ring = KeyRing::from_parts(keys, i16::from_be_bytes(*current))?;
    Some(OpenedRing {
        ring,
        check: KeyCheck::parse(check)?,
        extra: Zeroizing::new(extra.to_vec()),
    })
}
