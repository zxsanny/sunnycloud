//! The form of an encrypted name, for the server, which has no key (`vault_format.md`, Encrypted names).

use crate::name::{NameError, ValidName, check_name_form, validate_name};

/// Every name that `vault-core` sealed before version 2 of the names is this long.
const SHORT_LEN: usize = 216;
/// Every name of version 2 is this long (owner decision D73).
const LONG_LEN: usize = 1444;
/// The most that a name of version 2 takes with the suffix of a conflict copy: as much room for the suffix as the
/// short form has within 255 bytes.
pub const MAX_LONG_SEALED_NAME_BYTES: usize = LONG_LEN + 39;

/// Whether `name` has the form of an encrypted name: 216 or 1,444 base64url characters, alone or followed by the
/// suffix that [`conflict_copy_name`](crate::conflict_copy_name) gives a copy. Says nothing about the content.
pub fn is_sealed_name(name: &str) -> bool {
    is_sealed_of(SHORT_LEN, name) || is_long_sealed_name(name)
}

/// Whether `name` has the long form of an encrypted name, which only an entry of a vault may have.
pub fn is_long_sealed_name(name: &str) -> bool {
    is_sealed_of(LONG_LEN, name)
}

fn is_sealed_of(len: usize, name: &str) -> bool {
    name.split_at_checked(len).is_some_and(|(sealed, rest)| {
        sealed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            && (rest.is_empty() || rest.starts_with(" ("))
    })
}

/// The rule for the name of an entry that may be in a vault: what [`validate_name`] accepts, or the long form of an
/// encrypted name in at most [`MAX_LONG_SEALED_NAME_BYTES`]. The caller refuses the long form outside a vault.
pub fn validate_stored_name(s: &str) -> Result<ValidName, NameError> {
    if s.len() > MAX_LONG_SEALED_NAME_BYTES || !is_long_sealed_name(s) {
        return validate_name(s);
    }
    check_name_form(s)?;
    Ok(ValidName(s.to_owned()))
}
