//! The recovery key text of `vault_format.md` (IT-19-10, owner decision D51).

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The key `00 01 02 … 1f` and its text, as the contract states it.
const CONTRACT_TEXT: &str = "000G-40R4-0M30-E209-185G-R38E-1W81-24GK-2GAH-C5RR-34D1-P70X-3RFJ-2DYM";

fn key(bytes: [u8; 32]) -> Key {
    let mut key = Key::zeroed();
    *key.bytes_mut() = bytes;
    key
}

fn contract_key() -> [u8; 32] {
    core::array::from_fn(|place| place as u8)
}

/// Key `number` of a fixed series.
fn series(number: u32) -> Key {
    key(*blake3::hash(&number.to_le_bytes()).as_bytes())
}

fn read(text: &str) -> Result<[u8; 32], VaultError> {
    from_text(text).map(|key| *key.bytes())
}

#[test]
fn the_text_of_the_contract_is_written_and_read() {
    // Arrange
    let bytes = contract_key();

    // Act
    let text = to_text(&key(bytes));

    // Assert
    assert_eq!(text.as_str(), CONTRACT_TEXT);
    assert_eq!(read(&text), Ok(bytes));
}

#[test]
fn every_way_of_typing_the_same_symbols_reads_the_same_key() {
    // Arrange
    let plain = CONTRACT_TEXT.replace('-', "");
    let typed = [
        CONTRACT_TEXT.to_lowercase(),
        plain.clone(),
        plain.chars().flat_map(|c| [c, ' ']).collect(),
        CONTRACT_TEXT.replace('-', "\r\n"),
        CONTRACT_TEXT.replace('-', " \u{2013} "),
        CONTRACT_TEXT.replace('0', "O").replace('1', "I"),
        CONTRACT_TEXT.replace('0', "o").replace('1', "l"),
    ];

    for text in typed {
        // Act
        let outcome = read(&text);

        // Assert
        assert_eq!(outcome, Ok(contract_key()), "{text:?}");
    }
}

#[test]
fn texts_that_are_not_56_known_symbols_are_refused() {
    // Arrange
    let refused = [
        String::new(),
        CONTRACT_TEXT[1..].to_string(),
        CONTRACT_TEXT[..CONTRACT_TEXT.len() - 1].to_string(),
        CONTRACT_TEXT.to_string() + "0",
        CONTRACT_TEXT.repeat(2),
        CONTRACT_TEXT.replacen('G', "U", 1),
        // A Cyrillic letter that looks like E is not an E, so one symbol is missing.
        CONTRACT_TEXT.replacen('E', "\u{0415}", 1),
        "0".repeat(56),
    ];

    for text in refused {
        // Act
        let outcome = read(&text);

        // Assert
        assert_eq!(outcome, Err(VaultError::RecoveryKeyInvalid), "{text:?}");
    }
}

/// AZ-4010 AC-6: 1,000 wrong symbols and 1,000 swapped neighbours, spread over 100 keys. One in 2^24 could pass the
/// checksum; none of these fixed cases does.
#[test]
fn two_thousand_typing_mistakes_are_all_refused() {
    // Arrange
    let mut substitutions: Vec<String> = Vec::new();
    let mut transpositions: Vec<String> = Vec::new();
    for number in 0..100 {
        let text = to_text(&series(number)).replace('-', "");
        let symbols = text.as_bytes();
        for step in 0..10usize {
            let place = (number as usize * 7 + step * 5) % SYMBOLS;
            let value = ALPHABET.iter().position(|s| *s == symbols[place]);
            let other = (value.expect("a symbol of the alphabet") + 1 + step * 3) % 32;
            let mut wrong = symbols.to_vec();
            wrong[place] = ALPHABET[other];
            substitutions.push(String::from_utf8(wrong).expect("ASCII"));
        }
        let swaps = (0..SYMBOLS - 1).filter(|place| symbols[*place] != symbols[place + 1]);
        transpositions.extend(swaps.take(10).map(|place| {
            let mut wrong = symbols.to_vec();
            wrong.swap(place, place + 1);
            String::from_utf8(wrong).expect("ASCII")
        }));
    }

    // Act
    let refused = |texts: &[String]| {
        texts
            .iter()
            .filter(|text| read(text) == Err(VaultError::RecoveryKeyInvalid))
            .count()
    };

    // Assert
    assert_eq!((substitutions.len(), refused(&substitutions)), (1000, 1000));
    assert_eq!(
        (transpositions.len(), refused(&transpositions)),
        (1000, 1000)
    );
}
