//! The sealed ring of `KeyringTransfer` (D17): HPKE (RFC 9180) base mode with X-Wing (ML-KEM-768 + X25519),
//! HKDF-SHA256 and ChaCha20Poly1305.
//!
//! Sealed bytes: suite id (one byte) || encapsulated key (1,120 bytes) || ciphertext. The suite id is the AAD and
//! the fixed label is the HPKE `info`, so neither can be changed without the open failing.
//!
//! Plaintext: magic `SCKR`, version byte, current id (i16, big endian), key count (u16, big endian), then per key
//! `id (i16, big endian) || 32 key bytes`, then the key check file to the end.

use std::collections::BTreeMap;

use contracts::{KeyTransferError, RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret, SealedRing};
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
const INFO: &[u8] = b"sunnycloud key ring transfer v1";
const MAGIC: &[u8; 4] = b"SCKR";
const VERSION: u8 = 1;
const ID_LEN: usize = 2;
const HEADER_LEN: usize = MAGIC.len() + 1 + ID_LEN + 2;
const ENTRY_LEN: usize = ID_LEN + MASTER_KEY_LEN;

/// A ring as it came out of a sealed ring: the keys with the current id, and the sender's key check file, which
/// every key verified against.
pub(crate) struct OpenedRing {
    pub ring: KeyRing,
    pub check: KeyCheck,
}

/// A new key pair for a data server: the 32-byte X-Wing seed and its public key. The seed comes from the operating
/// system's generator; a failure there is `Unexpected`.
pub fn generate_recipient_key_pair()
-> Result<(RecipientSecret, [u8; RECIPIENT_PUBLIC_KEY_LEN]), KeyTransferError> {
    let mut seed = Zeroizing::new([0_u8; 32]);
    getrandom::fill(seed.as_mut_slice())
        .map_err(|_| unexpected("system randomness unavailable"))?;
    let secret = RecipientSecret(seed);
    let private = private_key(&secret).map_err(|_| unexpected("recipient seed refused"))?;
    let public = SuiteKem::sk_to_pk(&private).to_bytes().into();
    Ok((secret, public))
}

/// Seals `ring` and the key check file to `recipient`. A public key the KEM refuses is `Unexpected`.
pub(crate) fn seal(
    ring: &KeyRing,
    check: &KeyCheck,
    recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
) -> Result<SealedRing, KeyTransferError> {
    let public =
        PublicKey::from_bytes(recipient).map_err(|_| unexpected("recipient public key refused"))?;
    let plaintext = encode(ring, check)?;
    let (encapped, ciphertext) = hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, SuiteKem>(
        &OpModeS::Base,
        &public,
        INFO,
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

/// Opens and checks a sealed ring. Another suite, another recipient, damaged bytes, a malformed plaintext and a key
/// the enclosed key check file does not verify are all `Rejected`.
pub(crate) fn open(
    sealed: &SealedRing,
    recipient: &RecipientSecret,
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
            INFO,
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

fn private_key(secret: &RecipientSecret) -> Result<PrivateKey, hpke::HpkeError> {
    PrivateKey::from_bytes(secret.0.as_slice())
}

fn unexpected(what: &'static str) -> KeyTransferError {
    KeyTransferError::Unexpected(event_fault(what, BlobIds::default()))
}

fn encode(ring: &KeyRing, check: &KeyCheck) -> Result<Zeroizing<Vec<u8>>, KeyTransferError> {
    let (current, _) = ring
        .current()
        .ok_or_else(|| unexpected("ring has no current key"))?;
    let keys: Vec<(i16, &MasterSecret)> = ring.iter().collect();
    let count = u16::try_from(keys.len()).map_err(|_| unexpected("ring too large"))?;
    let check = check.encode();
    let mut bytes = Zeroizing::new(Vec::with_capacity(
        HEADER_LEN + keys.len() * ENTRY_LEN + check.len(),
    ));
    bytes.extend_from_slice(MAGIC);
    bytes.push(VERSION);
    bytes.extend_from_slice(&current.to_be_bytes());
    bytes.extend_from_slice(&count.to_be_bytes());
    for (id, secret) in keys {
        bytes.extend_from_slice(&id.to_be_bytes());
        bytes.extend_from_slice(secret.as_bytes());
    }
    bytes.extend_from_slice(&check);
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Option<OpenedRing> {
    let body = bytes
        .strip_prefix(MAGIC.as_slice())?
        .strip_prefix(&[VERSION])?;
    let (current, body) = body.split_first_chunk::<ID_LEN>()?;
    let (count, body) = body.split_first_chunk::<2>()?;
    let count = usize::from(u16::from_be_bytes(*count));
    let (entries, check) = body.split_at_checked(count.checked_mul(ENTRY_LEN)?)?;
    let mut keys = BTreeMap::new();
    for entry in entries.chunks_exact(ENTRY_LEN) {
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
    })
}
