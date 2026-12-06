//! The replication password of a key bundle and its SCRAM-SHA-256 verifier (D21). The password is made fresh at each
//! seal and leaves the main server only inside the sealed bundle; the main server keeps the verifier only while the
//! bundle waits for its confirmation. The verifier is the text PostgreSQL stores for a SCRAM-SHA-256 password
//! (RFC 5802, RFC 7677): `SCRAM-SHA-256$4096:<salt>$<StoredKey>:<ServerKey>` in standard base64, with
//! SaltedPassword = PBKDF2-HMAC-SHA-256(password, salt, 4096) (one 32-byte block), ClientKey = HMAC(SaltedPassword,
//! "Client Key"), StoredKey = SHA-256(ClientKey), ServerKey = HMAC(SaltedPassword, "Server Key").

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contracts::ScramVerifier;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const ITERATIONS: u32 = 4_096;
const PASSWORD_BYTES: usize = 32;
pub(crate) const SALT_LEN: usize = 16;
const KEY_LEN: usize = 32;

type HmacSha256 = Hmac<Sha256>;

/// Why a password or a verifier could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScramFailure {
    /// The operating system's generator failed.
    RandomUnavailable,
    /// The HMAC refused the password as a key (it takes keys of any length, so this does not happen).
    HmacKey,
}

impl ScramFailure {
    pub(crate) fn what(self) -> &'static str {
        match self {
            ScramFailure::RandomUnavailable => "system randomness unavailable",
            ScramFailure::HmacKey => "replication password refused as an HMAC key",
        }
    }
}

/// A fresh replication password: 32 random bytes as 64 lowercase hex characters, so it is ASCII (SASLprep leaves it
/// unchanged) and safe in a connection string.
pub(crate) fn new_password() -> Result<Zeroizing<String>, ScramFailure> {
    let mut bytes = Zeroizing::new([0_u8; PASSWORD_BYTES]);
    getrandom::fill(bytes.as_mut_slice()).map_err(|_| ScramFailure::RandomUnavailable)?;
    let mut text = Zeroizing::new(String::with_capacity(PASSWORD_BYTES * 2));
    for byte in bytes.iter() {
        text.push(hex_digit(byte >> 4));
        text.push(hex_digit(byte & 0x0f));
    }
    Ok(text)
}

/// The verifier of `password` with a fresh 16-byte salt.
pub(crate) fn new_verifier(password: &str) -> Result<ScramVerifier, ScramFailure> {
    let mut salt = [0_u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|_| ScramFailure::RandomUnavailable)?;
    verifier(password, &salt)
}

/// The verifier of `password` with `salt`. The salt is a parameter so that a known vector can pin the result.
pub fn verifier(password: &str, salt: &[u8; SALT_LEN]) -> Result<ScramVerifier, ScramFailure> {
    let salted = salted_password(password.as_bytes(), salt)?;
    let client_key = Zeroizing::new(hmac(salted.as_slice(), b"Client Key")?);
    let stored_key: [u8; KEY_LEN] = Sha256::digest(client_key.as_slice()).into();
    let server_key = hmac(salted.as_slice(), b"Server Key")?;
    Ok(ScramVerifier(format!(
        "SCRAM-SHA-256${ITERATIONS}:{}${}:{}",
        STANDARD.encode(salt),
        STANDARD.encode(stored_key),
        STANDARD.encode(server_key)
    )))
}

/// PBKDF2-HMAC-SHA-256 for one output block (32 bytes, block index 1).
fn salted_password(password: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, ScramFailure> {
    let keyed = keyed(password)?;
    let mut first = keyed.clone();
    first.update(salt);
    first.update(&1_u32.to_be_bytes());
    let mut block = Zeroizing::new(output(first));
    let mut result = block.clone();
    for _ in 1..ITERATIONS {
        let mut next = keyed.clone();
        next.update(block.as_slice());
        *block = output(next);
        for (out, byte) in result.iter_mut().zip(block.iter()) {
            *out ^= byte;
        }
    }
    Ok(result)
}

fn hmac(key: &[u8], message: &[u8]) -> Result<[u8; KEY_LEN], ScramFailure> {
    let mut mac = keyed(key)?;
    mac.update(message);
    Ok(output(mac))
}

fn keyed(key: &[u8]) -> Result<HmacSha256, ScramFailure> {
    <HmacSha256 as KeyInit>::new_from_slice(key).map_err(|_| ScramFailure::HmacKey)
}

fn output(mac: HmacSha256) -> [u8; KEY_LEN] {
    mac.finalize().into_bytes().into()
}

fn hex_digit(nibble: u8) -> char {
    char::from(b"0123456789abcdef"[usize::from(nibble & 0x0f)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verifier_matches_a_known_vector() {
        // Arrange
        let salt: [u8; SALT_LEN] = STANDARD
            .decode("W22ZaJ0SNY7soEsUEjb6gQ==")
            .expect("salt")
            .try_into()
            .expect("16 bytes");

        // Act
        let made = verifier("pencil", &salt).expect("verifier");

        // Assert
        assert_eq!(
            made.0,
            "SCRAM-SHA-256$4096:W22ZaJ0SNY7soEsUEjb6gQ==$WG5d8oPm3OtcPnkdi4Uo7BkeZkBFzpcXkuLmtbsT4qY=:\
             wfPLwcE6nTWhTAmQ7tl2KeoiWGPlZqQxSrmfPwDl2dU="
        );
    }

    #[test]
    fn passwords_and_salts_are_fresh_and_the_password_is_ascii_hex() {
        // Arrange
        let password = new_password().expect("password");

        // Act
        let other = new_password().expect("other password");
        let first = new_verifier(&password).expect("verifier");
        let second = new_verifier(&password).expect("verifier again");

        // Assert
        assert_eq!(password.len(), 64);
        assert!(password.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(*password, *other);
        assert_ne!(first.0, second.0, "the salt is fresh");
        assert!(!first.0.contains(password.as_str()));
        assert!(first.0.starts_with("SCRAM-SHA-256$4096:"));
    }
}
