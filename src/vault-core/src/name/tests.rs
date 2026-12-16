//! AZ-4659: a sealed name survives the server's name rules and says when it was changed.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::Cell;

use sc_names::{NameKey, NameLookup, conflict_copy_name, name_key, validate_name};

use super::*;
use crate::KnownVault;
use crate::secret::Key;
use crate::tests::{Seeded, seeded, vault};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const LONGEST: &str = "Протокол засідання наукової ради від 16 грудня 2026 р. (2026).pdf";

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

/// Reports the first `0` names it is asked about as taken.
struct FirstTaken(Cell<u32>);

impl NameLookup for FirstTaken {
    fn is_taken(&self, _: &NameKey) -> bool {
        let left = self.0.get();
        self.0.set(left.saturating_sub(1));
        left > 0
    }
}

/// Random bytes that count up.
struct Replay(u8);

impl RandomSource for Replay {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest {
            *byte = self.0;
            self.0 += 1;
        }
        Ok(())
    }
}

/// Made outside this crate by `_docs/03_implementation/spikes/AZ-4659_known_names.py`.
#[test]
fn known_names_are_byte_for_byte_those_of_the_written_format() {
    // Arrange
    let mut known = Replay(0);
    let vault = UnlockedVault {
        known: KnownVault {
            vault_id: random(&mut known).expect("this source never fails"),
            generation: 1,
            seal: [0; 32],
        },
        key: Key::random(&mut known).expect("this source never fails"),
        name: Zeroizing::new(String::new()),
    };
    let id = FileId::new(&mut Replay(0xD0)).expect("this source never fails");

    // Act
    let file = seal_name(&vault, "Звіт 2026.pdf", Some(&id), &mut Replay(0x40));
    let folder = seal_name(&vault, "Папери", None, &mut Replay(0x40));

    // Assert
    assert_eq!(
        file.as_deref(),
        Ok(
            "AUBBQkNERUZHSElKS0xNTk9QUVJTVFVWV3W4VHOAzgAdjXF29ccEOQY52ffYzTCi5ZxHi_TQTQmcyNVio9hfmjOhBuz0QSdC\
Vqgm469TYs2Mt8wL5LQqeb6OJuHLMtWwwtrmau2lf18l96CW1Rvq4eeRgNFrzzv80XpBQU2E3WJd90RbCIjaxcnQzlsxCajBNktpIAxdMjI9qBeAlXWt\
ZaWk"
        )
    );
    assert_eq!(
        folder.as_deref(),
        Ok(
            "AUBBQkNERUZHSElKS0xNTk9QUVJTVFVWV6VphqBUG9bKVaisLhvZ59kk2f_YzzGL5Ku2ORRaeyfsrLNio9hfmjOhBuz0QSdC\
Vqgm469TYs2Mt8wL5LQqeb6OJuHLMtWwwtrmau2lf18l96CW1Rvq4eeRgNFrzzv80XpBQU2E3WJd90RbCIjaxcnQzlsxCajBNktqdSJS6Nry4vYjNvZN\
tsOF"
        )
    );
}

#[test]
fn names_come_back_after_the_servers_name_rules() {
    // Arrange
    let mut source = seeded(1);
    let vault = vault(&mut source);
    assert_eq!(LONGEST.len(), ENTRY_NAME_MAX_BYTES, "the longest name");
    let names = [
        "Readme.md",
        "README.MD",
        "й",
        "\u{0438}\u{0306}",
        "写真 📷.heic",
        "straße",
        "STRASSE",
        "x",
        LONGEST,
    ];
    let mut keys = Vec::new();

    for name in names.iter().chain(&names) {
        for (text, kind, id) in sealed(&vault, name, &mut source) {
            // Act
            let stored = validate_name(&text).expect("the server accepts a sealed name");
            keys.push(name_key(&stored).as_str().to_string());
            let opened = open_name(&vault, stored.as_str(), kind).expect("its own name");

            // Assert
            assert_eq!(opened.name.as_str(), *name);
            assert_eq!(opened.file_id, id);
            assert_eq!(opened.server_suffix, "");
            assert_eq!(text.len(), SEALED_NAME_LEN, "the length shows nothing");
        }
    }
    let all = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), all, "two sealed names share a key");
}

#[test]
fn copies_of_copies_made_by_the_server_stay_readable() {
    // Arrange: labels that a device can have, and a folder where the first names are taken.
    let mut source = seeded(2);
    let vault = vault(&mut source);
    let at = sc_clock::Timestamp::from_unix_micros(1_793_889_059_000_000);
    let long = "Ноутбук ".repeat(30);
    let labels = ["", "v1.2", "laptop", "a.b.c.d", ".", &long];

    for first_taken in [0, 1, 998] {
        for label in labels {
            for (text, kind, id) in sealed(&vault, LONGEST, &mut source) {
                let mut listed = validate_name(&text).expect("the server accepts a sealed name");
                for copy in 1..=5 {
                    let taken = FirstTaken(Cell::new(first_taken));

                    // Act
                    listed = conflict_copy_name(&listed, at, label, &taken);
                    let opened = open_name(&vault, listed.as_str(), kind);

                    // Assert
                    let opened = opened.unwrap_or_else(|error| {
                        panic!("copy {copy} for {label:?}, {first_taken} taken: {error}")
                    });
                    assert_eq!(opened.name.as_str(), LONGEST);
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
    for text in ["", "Звіт.pdf", &plain, cut, &cyrillic] {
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
    too_long[FILE_ID_LEN] = ENTRY_NAME_MAX_BYTES as u8 + 1;
    let mut hidden = [0; CONTENT_LEN];
    hidden[CONTENT_LEN - 1] = b'x';
    let mut not_text = [0; CONTENT_LEN];
    not_text[FILE_ID_LEN] = 1;
    not_text[FILE_ID_LEN + 1] = 0xFF;

    for content in [too_long, hidden, not_text] {
        let mut bytes = [FORMAT_VERSION; BYTES_LEN];
        bytes[1..].copy_from_slice(&seal::<SEALED_LEN>(
            &vault.key.derive(KEY_CONTEXT),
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
    let too_long = seal_name(&vault, &"a".repeat(105), None, &mut source);
    let asked = source.0;
    let no_randomness = seal_name(&vault, "a", None, &mut source);

    // Assert
    assert_eq!(too_long, Err(VaultError::TooLarge { limit: 104 }));
    assert_eq!(asked, 0, "nothing was drawn for a name that is too long");
    assert_eq!(no_randomness, Err(VaultError::Rng));
}
