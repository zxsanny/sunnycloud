//! The embedded word list is EFF's published file, unmodified (owner decision D13), and `word` reads it by index.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// SHA-256 of https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt, 108,800 bytes (downloaded and measured
/// 2026-11-28 and again 2026-11-29).
const EFF_LARGE_WORDLIST_SHA256: &str =
    "addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e";
const EFF_LARGE_WORDLIST_BYTES: usize = 108_800;

/// The words of the list in line order, read from the text independently of `word` and its offset table.
pub(super) fn published_words() -> Vec<&'static str> {
    WORD_LIST
        .split_terminator('\n')
        .map(|line| line.split_once('\t').map_or("", |(_, word)| word))
        .collect()
}

/// The dice code of line `index`: its five base-6 digits, most significant first, each written as 1 to 6.
fn dice_code(index: usize) -> String {
    (0..DICE_DIGITS)
        .rev()
        .map(|digit| {
            let roll = (index / 6usize.pow(digit as u32)) % 6;
            char::from(b'1' + roll as u8)
        })
        .collect()
}

/// SHA-256 as lower-case hex, the form `sha256sum` prints and the licence note records.
fn sha256_hex(message: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(message)
        .iter()
        .map(|byte| alloc::format!("{byte:02x}"))
        .collect()
}

#[test]
fn word_list_is_the_published_eff_file_byte_for_byte() {
    // Arrange
    let list = WORD_LIST.as_bytes();

    // Act
    let digest = sha256_hex(list);

    // Assert
    assert_eq!(
        (list.len(), digest.as_str()),
        (EFF_LARGE_WORDLIST_BYTES, EFF_LARGE_WORDLIST_SHA256)
    );
}

#[test]
fn word_list_has_7776_dice_lines_in_order_with_unique_lowercase_words() {
    // Arrange
    let lines: Vec<&str> = WORD_LIST.split_terminator('\n').collect();

    // Act
    let parsed: Vec<(&str, &str)> = lines
        .iter()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    let out_of_order = parsed
        .iter()
        .enumerate()
        .filter(|(index, (code, _))| *code != dice_code(*index))
        .count();
    let not_lowercase = parsed
        .iter()
        .filter(|(_, word)| {
            word.is_empty() || !word.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        })
        .count();
    let hyphenated: Vec<&str> = parsed
        .iter()
        .map(|(_, word)| *word)
        .filter(|word| word.contains('-'))
        .collect();
    let distinct: BTreeSet<&str> = parsed.iter().map(|(_, word)| *word).collect();

    // Assert
    assert_eq!(
        (lines.len(), parsed.len(), distinct.len()),
        (
            PASSPHRASE_WORD_LIST_LEN,
            PASSPHRASE_WORD_LIST_LEN,
            PASSPHRASE_WORD_LIST_LEN
        )
    );
    assert_eq!((out_of_order, not_lowercase), (0, 0));
    // The only non-letter in the list; no word has a space, so one space separates words unambiguously.
    assert_eq!(hyphenated, ["drop-down", "felt-tip", "t-shirt", "yo-yo"]);
}

#[test]
fn word_reads_every_line_without_its_dice_digits() {
    // Arrange
    let published = published_words();

    // Act
    let looked_up: Vec<&str> = (0..PASSPHRASE_WORD_LIST_LEN as u16).map(word).collect();

    // Assert
    assert_eq!(
        (looked_up.first(), looked_up.last()),
        (Some(&"abacus"), Some(&"zoom"))
    );
    assert_eq!(looked_up, published);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[should_panic(expected = "is not `<5 dice digits>")]
fn line_table_refuses_crlf_line_ends() {
    // Arrange
    let crlf = WORD_LIST.replace('\n', "\r\n");

    // Act
    let _starts = line_starts(crlf.as_bytes());

    // Assert: the call panics (should_panic above).
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[should_panic(expected = "does not end after its 7,776th line feed")]
fn line_table_refuses_a_missing_line() {
    // Arrange
    let without_last_line = WORD_LIST
        .strip_suffix("66666\tzoom\n")
        .expect("the list ends with the line of index 7,775");

    // Act
    let _starts = line_starts(without_last_line.as_bytes());

    // Assert: the call panics (should_panic above).
}
