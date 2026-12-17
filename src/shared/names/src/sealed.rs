//! The form of an encrypted name, for the server, which has no key (`vault_format.md`, Encrypted names).

/// Every name that `vault-core` seals is this long.
const SEALED_LEN: usize = 216;

/// Whether `name` has the form of an encrypted name: 216 base64url characters, alone or followed by the suffix
/// that [`conflict_copy_name`](crate::conflict_copy_name) gives a copy. Says nothing about the content.
pub fn is_sealed_name(name: &str) -> bool {
    name.split_at_checked(SEALED_LEN)
        .is_some_and(|(sealed, rest)| {
            sealed
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                && (rest.is_empty() || rest.starts_with(" ("))
        })
}
