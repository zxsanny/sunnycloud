//! The vault file size limit (v1.2, E-30/c01, AZ-3927): a file in a vault may hold at most `max_vault_file_bytes`.
//! Membership is 02's answer, never the client's: `start_upload` reads the parent's `NodeView::vault` and refuses a
//! larger declared size before any block is sent; every commit checks again in its effect on the entry 02 publishes
//! (`PublishedEntry::vault` and `size`), so a commit into a vault folder other than the start's parent, an
//! `Existing` target and the batch path are all covered.
//!
//! The limit is on the file itself, and the server only sees it encrypted: 16 bytes longer per chunk
//! (`vault_format.md`, Chunk stream), with a chunk size it does not know. It allows for the smallest one; the client
//! applies the exact limit.

use contracts::{EffectError, PublishedEntry};
use sc_error::ErrorCode;

/// The entry failure of a vault file above the limit; `commit_upload` answers it as `VaultFileTooLarge`.
pub(crate) const VAULT_FILE_TOO_LARGE: ErrorCode = ErrorCode::VaultFileTooLarge;

/// What encryption adds to every chunk, and the smallest chunk of the format.
const TAG_BYTES: u64 = 16;
const SMALLEST_CHUNK_BYTES: u64 = 64 * 1024;

/// Whether `size` encrypted bytes may be a vault file of at most `max` bytes.
pub(crate) fn within_vault_limit(size: i64, max: u64) -> bool {
    let added = max.div_ceil(SMALLEST_CHUNK_BYTES) * TAG_BYTES;
    u64::try_from(size).is_ok_and(|size| size <= max.saturating_add(added))
}

/// The commit-time check, first in a commit effect's `on_entry`: it fails only that entry.
pub(crate) fn check_entry(entry: &PublishedEntry, max: u64) -> Result<(), EffectError> {
    if entry.vault && !within_vault_limit(entry.size, max) {
        Err(EffectError::Entry(VAULT_FILE_TOO_LARGE))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sc_ids::FileHash;
    use uuid::Uuid;

    use super::*;

    const LIMIT: u64 = 104_857_600;
    /// 100 MiB in 1,600 chunks of 64 KiB, encrypted.
    const LARGEST: i64 = 104_883_200;

    fn entry(vault: bool, size: i64) -> PublishedEntry {
        PublishedEntry {
            account_id: Uuid::nil(),
            node_id: Uuid::nil(),
            revision_id: Uuid::nil(),
            content_hash: FileHash::from_bytes([1; 32]),
            media_type: None,
            size,
            import_hint: false,
            vault,
        }
    }

    #[test]
    fn within_vault_limit_accepts_a_file_at_the_limit_at_every_chunk_size() {
        // Arrange: the file with chunks of 4 MiB, 1 MiB and 64 KiB, and one byte more.
        let sizes = [104_858_000, 104_859_200, LARGEST, LARGEST + 1];

        // Act
        let checked = sizes.map(|size| within_vault_limit(size, LIMIT));

        // Assert
        assert_eq!(checked, [true, true, true, false]);
    }

    #[test]
    fn check_entry_refuses_a_vault_entry_above_the_limit_with_the_vault_code() {
        // Arrange
        let above = entry(true, LARGEST + 1);

        // Act
        let checked = check_entry(&above, LIMIT);

        // Assert
        assert_eq!(
            checked,
            Err(EffectError::Entry(ErrorCode::VaultFileTooLarge))
        );
    }

    #[test]
    fn check_entry_passes_a_vault_entry_at_the_limit_and_any_entry_outside_a_vault() {
        // Arrange
        let entries = [entry(true, LARGEST), entry(false, LARGEST + 1)];

        // Act
        let checked = entries.map(|entry| check_entry(&entry, LIMIT));

        // Assert
        assert_eq!(checked, [Ok(()), Ok(())]);
    }
}
