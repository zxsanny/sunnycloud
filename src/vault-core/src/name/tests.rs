//! AZ-4659, AZ-4779: a sealed name survives the server's name rules and says when it was changed.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use sc_names::{conflict_copy_name, is_sealed_name, name_key, validate_stored_name};

use super::*;
use crate::tests::{Seeded, seeded, vault};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// [`ENTRY_NAME_MAX_CHARS`] letters.
fn longest() -> String {
    format!(
        "{}.pdf",
        "Протокол засідання ради від 16.12.26 "
            .repeat(7)
            .chars()
            .take(252)
            .collect::<String>()
    )
}

fn file_id(source: &mut Seeded) -> FileId {
    FileId::new(source).expect("the seeded source never fails")
}

/// The names of both kinds, each once as a file's and once as a folder's.
fn sealed(
    vault: &UnlockedVault,
    name: &str,
    source: &mut Seeded,
) -> [(String, EntryKind, Option<FileId>); 2] {
    let id = file_id(source);
    [(EntryKind::File, Some(id)), (EntryKind::Folder, None)].map(|(kind, id)| {
        let text = seal_name(vault, name, id.as_ref(), source).expect("a name within the limit");
        (text, kind, id)
    })
}

#[test]
fn names_come_back_after_the_servers_name_rules() {
    // Arrange
    let mut source = seeded(1);
    let vault = vault(&mut source);
    let (longest, emoji) = (longest(), "📷".repeat(ENTRY_NAME_MAX_CHARS));
    assert_eq!(longest.chars().count(), ENTRY_NAME_MAX_CHARS);
    let names = [
        "Readme.md",
        "README.MD",
        "й",
        "\u{0438}\u{0306}",
        "写真 📷.heic",
        "straße",
        "STRASSE",
        "x",
        &longest,
        &emoji,
    ];
    let mut keys = Vec::new();

    for name in names.iter().chain(&names) {
        for (text, kind, id) in sealed(&vault, name, &mut source) {
            // Act
            let stored = validate_stored_name(&text).expect("the server accepts a sealed name");
            keys.push(name_key(&stored).as_str().to_string());
            let opened = open_name(&vault, stored.as_str(), kind).expect("its own name");

            // Assert
            assert_eq!(opened.name.as_str(), *name);
            assert_eq!(opened.file_id, id);
            assert_eq!(opened.server_suffix, "");
            assert_eq!(text.len(), SEALED_NAME_LEN, "the length shows nothing");
            assert!(is_sealed_name(&text), "the server takes it into a vault");
        }
    }
    let all = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), all, "two sealed names share a key");
}

#[test]
fn copies_of_copies_made_by_the_server_stay_readable() {
    // Arrange: labels that a device can have, and the numbers of the first, second and last copy that keep the name whole.
    let mut source = seeded(2);
    let vault = vault(&mut source);
    let at = sc_clock::Timestamp::from_unix_micros(1_793_889_059_000_000);
    let long = "Ноутбук ".repeat(30);
    let longest = longest();
    let labels = ["", "v1.2", "laptop", "a.b.c.d", ".", &long];

    for number in [1, 2, 999] {
        for label in labels {
            for (text, kind, id) in sealed(&vault, &longest, &mut source) {
                let mut listed =
                    validate_stored_name(&text).expect("the server accepts a sealed name");
                for copy in 1..=5 {
                    // Act
                    listed = conflict_copy_name(&listed, at, label, number);
                    let opened = open_name(&vault, listed.as_str(), kind);

                    // Assert
                    assert!(is_sealed_name(listed.as_str()), "the server takes it again");
                    let opened = opened.unwrap_or_else(|error| {
                        panic!("copy {copy} for {label:?}, number {number}: {error}")
                    });
                    assert_eq!(opened.name.as_str(), longest);
                    assert_eq!(opened.file_id, id);
                    assert_eq!(opened.server_suffix, listed.as_str()[SEALED_NAME_LEN..]);
                    assert!(opened.server_suffix.contains(" (conflict copy "));
                }
            }
        }
    }
}

#[test]
fn altered_foreign_and_plain_names_are_refused() {
    // Arrange
    let mut source = seeded(3);
    let (vault, other) = (vault(&mut source), vault(&mut source));
    let [(file, ..), (folder, ..)] = sealed(&vault, "Звіт.pdf", &mut source);
    let refused = |text: &str, kind| open_name(&vault, text, kind).err();

    for place in 0..SEALED_NAME_LEN {
        // Act: one character becomes another one of the same alphabet.
        let mut altered = file.clone().into_bytes();
        altered[place] = if altered[place] == b'A' { b'B' } else { b'A' };
        let altered = String::from_utf8(altered).expect("ASCII");
        let error = refused(&altered, EntryKind::File);

        // Assert: the first 8 bits are the version.
        let expected = match place {
            0 | 1 if error == Some(VaultError::UnknownVersion) => VaultError::UnknownVersion,
            _ => VaultError::NameRejected,
        };
        assert_eq!(error, Some(expected), "character {place}");
    }

    let rejected = Some(VaultError::NameRejected);
    assert_eq!(refused(&file, EntryKind::Folder), rejected);
    assert_eq!(refused(&folder, EntryKind::File), rejected);
    let foreign = open_name(&other, &file, EntryKind::File);
    assert_eq!(foreign.err(), rejected, "a name of another vault");
    let plain = "holiday photo ".repeat(18);
    let cut = &file[..SEALED_NAME_LEN - 1];
    let cyrillic = "ж".repeat(127);
    let (long_plain, long_cyrillic) = (plain.repeat(8), cyrillic.repeat(8));
    for text in [
        "",
        "Звіт.pdf",
        &plain,
        cut,
        &cyrillic,
        &long_plain,
        &long_cyrillic,
    ] {
        assert_eq!(refused(text, EntryKind::File), rejected, "{text:?}");
    }
}

/// A holder of the key could seal a content that breaks the layout; it is refused and never read past its end.
#[test]
fn sealed_content_that_breaks_the_layout_is_refused() {
    // Arrange
    let mut source = seeded(4);
    let vault = vault(&mut source);
    let mut too_long = [0; CONTENT_LEN];
    too_long[FILE_ID_LEN..FILE_ID_LEN + 2].copy_from_slice(&(NAME_ROOM as u16 + 1).to_be_bytes());
    let mut hidden = [0; CONTENT_LEN];
    hidden[CONTENT_LEN - 1] = b'x';
    let mut not_text = [0; CONTENT_LEN];
    not_text[FILE_ID_LEN + 1] = 1;
    not_text[FILE_ID_LEN + 2] = 0xFF;

    for content in [too_long, hidden, not_text] {
        let mut bytes = [V2.version; BYTES_LEN];
        bytes[1..].copy_from_slice(&seal::<SEALED_LEN>(
            &vault.key.derive(V2.key_context),
            &random(&mut source).expect("the seeded source never fails"),
            binding(EntryKind::Folder, &vault.known.vault_id).as_ref(),
            &content,
        ));

        // Act
        let opened = open_name(&vault, &URL_SAFE_NO_PAD.encode(bytes), EntryKind::Folder);

        // Assert
        assert_eq!(opened.err(), Some(VaultError::NameRejected));
    }
}

#[test]
fn a_name_above_the_limit_or_without_random_bytes_is_not_sealed() {
    /// Fails, and counts how often it was asked.
    struct Failing(u32);
    impl RandomSource for Failing {
        fn fill(&mut self, _: &mut [u8]) -> Result<(), VaultError> {
            self.0 += 1;
            Err(VaultError::Rng)
        }
    }

    // Arrange
    let vault = vault(&mut seeded(5));
    let mut source = Failing(0);

    // Act
    let too_long = seal_name(&vault, &"a".repeat(257), None, &mut source);
    let composed_too_long = seal_name(&vault, &"\u{0457}".repeat(257), None, &mut source);
    let asked = source.0;
    let no_randomness = seal_name(&vault, "a", None, &mut source);

    // Assert
    for refused in [too_long, composed_too_long] {
        assert_eq!(refused, Err(VaultError::TooLarge { limit: 256 }));
    }
    assert_eq!(asked, 0, "nothing was drawn for a name that is too long");
    assert_eq!(no_randomness, Err(VaultError::Rng));
}
