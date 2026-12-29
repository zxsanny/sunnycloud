//! The recovery key as text (`vault_format.md`, Recovery key text; owner decision D51).

#[cfg(feature = "passphrase-policy")]
use alloc::string::String;

use zeroize::Zeroizing;

use crate::VaultError;
use crate::secret::{KEY_LEN, Key, Mac};

/// Crockford base32: no I, L, O, U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CHECK_CONTEXT: &[u8] = b"sunnycloud vault recovery check v1";
const CHECK_LEN: usize = 3;
const PAYLOAD_LEN: usize = KEY_LEN + CHECK_LEN;
const SYMBOLS: usize = PAYLOAD_LEN * 8 / 5;
/// 5 bytes are 8 symbols, so the text needs no padding.
const BLOCK_BYTES: usize = 5;
const BLOCK_SYMBOLS: usize = 8;
#[cfg(feature = "passphrase-policy")]
const GROUP: usize = 4;

/// Its first [`CHECK_LEN`] bytes are the checksum.
fn check(key: &Key) -> Mac {
    key.mac(CHECK_CONTEXT)
}

/// 14 groups of 4 symbols joined by `-`.
#[cfg(feature = "passphrase-policy")]
pub(crate) fn to_text(key: &Key) -> Zeroizing<String> {
    let mut payload = Zeroizing::new([0u8; PAYLOAD_LEN]);
    payload[..KEY_LEN].copy_from_slice(key.bytes());
    payload[KEY_LEN..].copy_from_slice(&check(key).bytes()[..CHECK_LEN]);
    let mut text = Zeroizing::new(String::with_capacity(SYMBOLS + SYMBOLS / GROUP - 1));
    let mut written = 0;
    for block in payload.as_chunks::<BLOCK_BYTES>().0 {
        let bits = block
            .iter()
            .fold(0u64, |bits, byte| bits << 8 | u64::from(*byte));
        for place in (0..BLOCK_SYMBOLS).rev() {
            if written > 0 && written % GROUP == 0 {
                text.push('-');
            }
            text.push(char::from(ALPHABET[(bits >> (5 * place) & 31) as usize]));
            written += 1;
        }
    }
    text
}

fn symbol(letter: u8) -> Result<u8, VaultError> {
    let letter = match letter.to_ascii_uppercase() {
        b'O' => b'0',
        b'I' | b'L' => b'1',
        other => other,
    };
    ALPHABET
        .iter()
        .position(|known| *known == letter)
        .map(|value| value as u8)
        .ok_or(VaultError::RecoveryKeyInvalid)
}

/// Reads the text back as a person types it: case, spaces and dashes do not matter, O is 0, I and L are 1. A wrong
/// length, an unknown letter or a wrong checksum is `RecoveryKeyInvalid`.
pub(crate) fn from_text(text: &str) -> Result<Key, VaultError> {
    let mut symbols = Zeroizing::new([0u8; SYMBOLS]);
    let mut read = 0;
    for letter in text.bytes().filter(u8::is_ascii_alphanumeric) {
        *symbols
            .get_mut(read)
            .ok_or(VaultError::RecoveryKeyInvalid)? = symbol(letter)?;
        read += 1;
    }
    if read != SYMBOLS {
        return Err(VaultError::RecoveryKeyInvalid);
    }
    let mut payload = Zeroizing::new([0u8; PAYLOAD_LEN]);
    for (bytes, block) in payload
        .as_chunks_mut::<BLOCK_BYTES>()
        .0
        .iter_mut()
        .zip(symbols.as_chunks::<BLOCK_SYMBOLS>().0)
    {
        let bits = block
            .iter()
            .fold(0u64, |bits, value| bits << 5 | u64::from(*value));
        bytes.copy_from_slice(&bits.to_be_bytes()[8 - BLOCK_BYTES..]);
    }
    let (key_part, checksum) = payload
        .split_last_chunk::<CHECK_LEN>()
        .ok_or(VaultError::RecoveryKeyInvalid)?;
    let mut key = Key::zeroed();
    key.bytes_mut().copy_from_slice(key_part);
    if check(&key).matches(checksum) {
        Ok(key)
    } else {
        Err(VaultError::RecoveryKeyInvalid)
    }
}

#[cfg(all(test, feature = "passphrase-policy"))]
mod tests;
