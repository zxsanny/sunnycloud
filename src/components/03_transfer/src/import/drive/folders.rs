//! The folder picker of the Google Drive import (AZ-4731), with no I/O: which ids may be sent to Google, and the
//! subfolders of one folder as the person sees them.

use contracts::DriveFolderEntry;

use super::listing::{DriveItem, FOLDER};

/// The longest id the start route accepts for a chosen folder.
const MAX_ID: usize = 256;

/// Whether `id` can be a Drive id: 1 to 256 letters, digits, `-` or `_`. Anything else never reaches Google, so no
/// quote or space can change the query it is put in.
pub(crate) fn is_drive_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || b'_' == byte)
}

/// The folders among `items`, sorted by name (then id, for two of the same name).
pub(crate) fn subfolders(items: Vec<DriveItem>) -> Vec<DriveFolderEntry> {
    let mut folders: Vec<DriveFolderEntry> = items
        .into_iter()
        .filter(|item| item.mime_type == FOLDER)
        .map(|item| DriveFolderEntry {
            id: item.id,
            name: item.name,
        })
        .collect();
    folders.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    folders
}

#[cfg(test)]
mod tests {
    use sc_clock::Timestamp;

    use super::*;

    fn item(id: &str, name: &str, mime_type: &str) -> DriveItem {
        DriveItem {
            id: id.to_owned(),
            name: name.to_owned(),
            mime_type: mime_type.to_owned(),
            parent: Some("parent".to_owned()),
            size: None,
            md5: None,
            modified: Timestamp::from_unix_micros(0),
            owned_by_me: true,
            can_download: true,
        }
    }

    #[test]
    fn the_subfolders_are_the_folders_only_sorted_by_name() {
        // Arrange
        let items = vec![
            item("c", "Taxes", FOLDER),
            item("f", "notes.txt", "text/plain"),
            item("d", "Doc", "application/vnd.google-apps.document"),
            item("b", "Photos", FOLDER),
            item("a2", "Photos", FOLDER),
            item("s", "Link", "application/vnd.google-apps.shortcut"),
        ];

        // Act
        let folders = subfolders(items);

        // Assert
        let listed: Vec<(&str, &str)> = folders
            .iter()
            .map(|folder| (folder.id.as_str(), folder.name.as_str()))
            .collect();
        assert_eq!(listed, [("a2", "Photos"), ("b", "Photos"), ("c", "Taxes")]);
    }

    #[test]
    fn only_letters_digits_dash_and_underscore_make_a_drive_id() {
        // Arrange
        let good = ["1AbC-_x9", "root", &"a".repeat(256)];
        let bad = [
            "",
            "a b",
            "a'b",
            "a\\b",
            "x' or '1'='1",
            "ü",
            &"a".repeat(257),
            "a/b",
        ];

        // Act
        let good_ok: Vec<bool> = good.iter().map(|id| is_drive_id(id)).collect();
        let bad_ok: Vec<bool> = bad.iter().map(|id| is_drive_id(id)).collect();

        // Assert
        assert!(good_ok.iter().all(|ok| *ok), "{good_ok:?}");
        assert!(bad_ok.iter().all(|ok| !ok), "{bad_ok:?}");
    }
}
