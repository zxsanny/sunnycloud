use alloc::string::String;

use icu_normalizer::ComposingNormalizerBorrowed;
use zeroize::Zeroizing;

/// Every character of Unicode category Zs other than U+0020.
const OTHER_SPACES: [core::ops::RangeInclusive<char>; 6] = [
    '\u{00A0}'..='\u{00A0}',
    '\u{1680}'..='\u{1680}',
    '\u{2000}'..='\u{200A}',
    '\u{202F}'..='\u{202F}',
    '\u{205F}'..='\u{205F}',
    '\u{3000}'..='\u{3000}',
];
/// NFC makes a UTF-8 text at most three times as long (Unicode UAX 15, table of expansion factors).
const NFC_MAX_GROWTH: usize = 3;

/// The passphrase as the key derivation and the strength check use it (`vault_format.md`, Prepared passphrase; owner
/// decision D52): one kind of space, none at the ends, NFC. The same visible text typed on two systems gives the same
/// bytes. Both buffers have their final size from the start, so no copy is left behind unwiped.
pub(crate) fn prepared(passphrase: &str) -> Zeroizing<String> {
    let mut spaced = Zeroizing::new(String::with_capacity(passphrase.len()));
    spaced.extend(passphrase.chars().map(|c| {
        if OTHER_SPACES.iter().any(|range| range.contains(&c)) {
            ' '
        } else {
            c
        }
    }));
    let trimmed = spaced.trim_matches([' ', '\t', '\n', '\r']);
    let mut composed = Zeroizing::new(String::with_capacity(trimmed.len() * NFC_MAX_GROWTH));
    ComposingNormalizerBorrowed::new_nfc()
        .normalize_to(trimmed, &mut *composed)
        .expect("writing to a String cannot fail");
    composed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn the_same_visible_text_gives_the_same_bytes() {
        // Arrange: typed text, prepared text.
        let cases = [
            ("plain words stay", "plain words stay"),
            (
                "\u{0438}\u{0306} \u{0456}\u{0308} e\u{0301}",
                "\u{0439} \u{0457} \u{00E9}",
            ),
            (
                "a\u{00A0}b\u{1680}c\u{2000}d\u{200A}e\u{202F}f\u{205F}g\u{3000}h",
                "a b c d e f g h",
            ),
            ("\u{00A0} \tends\r\n\u{3000}", "ends"),
            ("inner  spaces\tkept", "inner  spaces\tkept"),
            ("Case Stays \u{2019}", "Case Stays \u{2019}"),
            // No compatibility mapping (NFKC): a full-width letter is another letter.
            ("\u{FF21}", "\u{FF21}"),
            (" \t ", ""),
        ];

        for (typed, expected) in cases {
            // Act
            let once = prepared(typed);
            let twice = prepared(&once);

            // Assert
            assert_eq!(once.as_str(), expected, "{typed:?}");
            assert_eq!(*twice, *once, "{typed:?} is not stable");
        }
    }

    /// The character with the largest growth still fits the buffer, so no reallocation leaves a copy.
    #[test]
    fn the_largest_growth_fits_the_reserved_buffer() {
        // Arrange: U+1D160 is the NFC expansion of factor 3 (4 to 12 bytes).
        let typed = "\u{1D160}".repeat(40);

        // Act
        let text = prepared(&typed);

        // Assert
        assert_eq!(text.len(), typed.len() * NFC_MAX_GROWTH);
        assert_eq!(text.capacity(), typed.len() * NFC_MAX_GROWTH);
    }
}
