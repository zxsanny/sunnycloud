//! What the server can tell about an entry of a vault: the form of its name and of its envelope (v1.2, AZ-4662;
//! `vault_format.md`). It has no key, so a client that writes a false form gets past it, into its own vault only.
//! The rule keeps readable files out: an upload, a new folder or a rename by a client that knows nothing of vaults.

use std::borrow::Cow;

use contracts::{EntryFailure, PublishEntry, TreeServiceError};
use sc_names::{NameError, ValidName, is_long_sealed_name, is_sealed_name};
use serde::Deserialize;
use uuid::Uuid;

/// The file header and the wrapped file key, 120 bytes, as base64url.
const ENVELOPE_LEN: usize = 160;

/// `client_meta` of a vault file: this key and no other (owner decision D9).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Meta<'a> {
    #[serde(borrow)]
    vault_envelope: Cow<'a, str>,
}

/// A name given to an entry of a vault has the form of an encrypted one; any other name has at most 255 bytes.
pub(crate) fn check_name(vault: Option<Uuid>, name: &ValidName) -> Result<(), TreeServiceError> {
    if vault.is_none() {
        return check_length(name)
            .map_err(|reason| TreeServiceError::NameInvalid(reason.to_string()));
    }
    if is_sealed_name(name.as_str()) {
        Ok(())
    } else {
        Err(TreeServiceError::VaultEntryNotEncrypted)
    }
}

/// `sc_names::validate_stored_name` lets the long form of an encrypted name through before the vault is known.
fn check_length(name: &ValidName) -> Result<(), NameError> {
    if is_long_sealed_name(name.as_str()) {
        Err(NameError::TooLong(name.as_str().len()))
    } else {
        Ok(())
    }
}

/// In a vault the envelope of a revision and, for a new file, its name have the form of encrypted ones; outside it the
/// name of a new file has at most 255 bytes. A name the
/// server gives itself (a copy) starts from one that passed here.
pub(crate) fn check_entry(
    vault: Option<Uuid>,
    new_name: Option<&ValidName>,
    entry: &PublishEntry,
) -> Result<(), EntryFailure> {
    if vault.is_none() {
        return new_name
            .map_or(Ok(()), check_length)
            .map_err(|reason| EntryFailure::NameInvalid(reason.to_string()));
    }
    let encrypted = new_name.is_none_or(|name| is_sealed_name(name.as_str()))
        && has_envelope(entry.revision.client_meta.as_deref());
    if encrypted {
        Ok(())
    } else {
        Err(EntryFailure::VaultEntryNotEncrypted)
    }
}

/// Whether `client_meta` has the form of an encrypted file's.
fn has_envelope(client_meta: Option<&str>) -> bool {
    client_meta
        .and_then(|meta| serde_json::from_str::<Meta<'_>>(meta).ok())
        .is_some_and(|meta| {
            meta.vault_envelope.len() == ENVELOPE_LEN
                && meta
                    .vault_envelope
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_envelope_of_the_right_length_alone_in_client_meta_has_the_form() {
        // Arrange
        let envelope = "Az09-_xy".repeat(20);
        let cases = [
            (Some(format!(r#"{{"vault_envelope":"{envelope}"}}"#)), true),
            (
                Some(format!(r#"{{ "vault_envelope" : "{envelope}" }}"#)),
                true,
            ),
            (None, false),
            (Some("{}".to_owned()), false),
            (Some(format!("\"{envelope}\"")), false),
            (
                Some(format!(r#"{{"vault_envelope":"{}"}}"#, &envelope[1..])),
                false,
            ),
            (
                Some(format!(r#"{{"vault_envelope":"{envelope}A"}}"#)),
                false,
            ),
            (
                Some(format!(r#"{{"vault_envelope":"+{}"}}"#, &envelope[1..])),
                false,
            ),
            (
                Some(format!(
                    r#"{{"vault_envelope":"{envelope}","device":"phone"}}"#
                )),
                false,
            ),
            (Some(r#"{"vault_envelope":null}"#.to_owned()), false),
        ];

        for (meta, expected) in cases {
            // Act
            let seen = has_envelope(meta.as_deref());

            // Assert
            assert_eq!(seen, expected, "{meta:?}");
        }
    }
}
