//! Passphrase policy (19 §3, RESTRICT-33): a vault passphrase has at least 12 characters and zxcvbn score 4,
//! or is generated. Behind the `passphrase-policy` feature because of the zxcvbn dictionary's WASM size (19
//! risk 5). Word choice for generated passphrases draws only from the injected [`RandomSource`].

use alloc::string::String;

use zeroize::Zeroizing;

use crate::constants::{
    GENERATED_PASSPHRASE_WORDS, PASSPHRASE_MIN_CHARS, PASSPHRASE_MIN_ZXCVBN_SCORE,
    PASSPHRASE_WORD_LIST_LEN,
};
use crate::prepare::prepared;
use crate::{RandomSource, VaultError};

/// Refuses a passphrase shorter than [`PASSPHRASE_MIN_CHARS`] characters (`TooShort`) or scoring below
/// [`PASSPHRASE_MIN_ZXCVBN_SCORE`] on zxcvbn (`TooWeak`). Length counts Unicode scalar values (Rust `char`s),
/// not bytes, of the prepared passphrase (`vault_format.md`, Prepared passphrase), the text the key is made from.
/// zxcvbn reads only the first 100 characters and runs with no user inputs.
pub fn check_passphrase(passphrase: &str) -> Result<(), VaultError> {
    check_prepared(&prepared(passphrase))
}

/// The same check on a passphrase that went through [`prepared`].
pub(crate) fn check_prepared(passphrase: &str) -> Result<(), VaultError> {
    if passphrase.chars().count() < PASSPHRASE_MIN_CHARS {
        return Err(VaultError::TooShort);
    }
    // zxcvbn copies the passphrase into allocations it frees without zeroizing (contract open point 10).
    let score = u8::from(zxcvbn::zxcvbn(passphrase, &[]).score());
    if score < PASSPHRASE_MIN_ZXCVBN_SCORE {
        return Err(VaultError::TooWeak);
    }
    Ok(())
}

/// The EFF large wordlist (owner decision D13), byte for byte as published at
/// <https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt>: 7,776 lines `<five dice digits>\t<word>\n`.
/// © Electronic Frontier Foundation, CC BY 4.0, unmodified; the attribution is in
/// `data/eff_large_wordlist.LICENSE.md` and every app that ships this feature shows it.
const WORD_LIST: &str = include_str!("../data/eff_large_wordlist.txt");
/// Dice digits at the start of every line; the tab follows them and the word follows the tab.
const DICE_DIGITS: usize = 5;
const WORD_OFFSET: usize = DICE_DIGITS + 1;

/// Byte offset of every line of [`WORD_LIST`], then the list length. Built at compile time, which also checks
/// the layout `word` relies on: exactly 7,776 lines, each five digits 1-6, a tab, one or more of `a-z` and `-`,
/// and a line feed. A file whose layout changes (a missing or extra line, CRLF line ends, a character outside
/// the alphabet) fails the build; a changed word in the same layout is caught by the pinned SHA-256 in the tests.
/// A `static`, so a lookup reads it in place instead of copying the table.
static LINE_STARTS: [u32; PASSPHRASE_WORD_LIST_LEN + 1] = line_starts(WORD_LIST.as_bytes());

const fn line_starts(list: &[u8]) -> [u32; PASSPHRASE_WORD_LIST_LEN + 1] {
    let mut starts = [0u32; PASSPHRASE_WORD_LIST_LEN + 1];
    let mut line = 0;
    let mut position = 0;
    while position < list.len() {
        let column = position - starts[line] as usize;
        let byte = list[position];
        let valid = match column {
            0..DICE_DIGITS => matches!(byte, b'1'..=b'6'),
            DICE_DIGITS => byte == b'\t',
            _ => matches!(byte, b'a'..=b'z' | b'-') || (byte == b'\n' && column > WORD_OFFSET),
        };
        assert!(
            valid,
            "the word list is not `<5 dice digits>\\t<a-z or ->\\n` on every line"
        );
        if byte == b'\n' {
            assert!(
                line < PASSPHRASE_WORD_LIST_LEN,
                "the word list has more than 7,776 lines"
            );
            line += 1;
            // The list is 108,800 bytes, so every offset fits in u32.
            starts[line] = (position + 1) as u32;
        }
        position += 1;
    }
    assert!(
        line == PASSPHRASE_WORD_LIST_LEN && starts[line] as usize == list.len(),
        "the word list does not end after its 7,776th line feed"
    );
    starts
}

/// Word `index` of the list: line `index` without its dice digits, tab and line feed. `index` is below
/// [`PASSPHRASE_WORD_LIST_LEN`] (every caller takes it from [`word_index`]).
fn word(index: u16) -> &'static str {
    let line = usize::from(index);
    let start = LINE_STARTS[line] as usize + WORD_OFFSET;
    let end = LINE_STARTS[line + 1] as usize - 1;
    &WORD_LIST[start..end]
}

/// `2^32 mod 7,776` (2^32 = 552,336 * 7,776 + 2,560): a 32-bit draw whose low product half falls below it is one
/// of the surplus values that would favour some indexes, so it is rejected (Lemire, "Fast random integer
/// generation in an interval", 2019).
const REJECT_BELOW: u32 = ((1u64 << 32) % PASSPHRASE_WORD_LIST_LEN as u64) as u32;
/// Consecutive rejected draws after which the source counts as failed (`Rng`). An honest source is rejected with
/// probability 2,560 / 2^32 per draw, so 8 in a row happen with probability below 10^-49; a source stuck on a
/// rejected value (all zero bytes, for one) would otherwise loop forever.
const MAX_DRAWS_PER_WORD: usize = 8;
/// Generated passphrases [`check_passphrase`] may refuse in a row before the source counts as failed (`Rng`).
/// An honest source draws a refused one (a word 5 or more times, about 1.6 * 10^-15) so rarely that 4 in a row
/// happen with probability below 10^-58. The cap bounds the work when every result is refused (a source stuck on
/// a value whose word, six times, scores below 4); it does not detect a stuck source in general: six copies of
/// most words score 4 and are accepted. A broken source is the `RandomSource`'s to report.
const MAX_GENERATIONS: usize = 4;

/// `(index, low half)` of the product `v * 7,776`: the high 32 bits are the word index, the low 32 bits decide
/// rejection against [`REJECT_BELOW`].
fn split_draw(draw: u32) -> (u16, u32) {
    let product = u64::from(draw) * PASSPHRASE_WORD_LIST_LEN as u64;
    // draw < 2^32, so product >> 32 < 7,776 and fits in u16; the low half is the product modulo 2^32.
    ((product >> 32) as u16, product as u32)
}

/// One word index below [`PASSPHRASE_WORD_LIST_LEN`], uniform: the 32-bit little-endian draw `v` maps to
/// `v * 7,776 / 2^32` and the 2,560 surplus values are rejected, so every index has exactly
/// `floor(2^32 / 7,776)` accepted draws. The maximum draw `u32::MAX` is accepted and gives the last index.
fn word_index(source: &mut dyn RandomSource) -> Result<u16, VaultError> {
    let mut draw = Zeroizing::new([0u8; 4]);
    for _ in 0..MAX_DRAWS_PER_WORD {
        source.fill(&mut draw[..])?;
        let (index, low_half) = split_draw(u32::from_le_bytes(*draw));
        if low_half >= REJECT_BELOW {
            return Ok(index);
        }
    }
    Err(VaultError::Rng)
}

/// The word indexes of one generated passphrase, all drawn before any word is used: a failing source returns
/// `Rng` and nothing else.
fn word_indexes(
    source: &mut dyn RandomSource,
) -> Result<Zeroizing<[u16; GENERATED_PASSPHRASE_WORDS]>, VaultError> {
    let mut indexes = Zeroizing::new([0u16; GENERATED_PASSPHRASE_WORDS]);
    for slot in indexes.iter_mut() {
        *slot = word_index(source)?;
    }
    Ok(indexes)
}

/// The words of `indexes` joined by one space, in a buffer allocated once at its final length, so no
/// reallocation leaves an unzeroized copy behind.
fn join_words(indexes: &[u16; GENERATED_PASSPHRASE_WORDS]) -> Zeroizing<String> {
    let letters: usize = indexes.iter().map(|index| word(*index).len()).sum();
    let mut passphrase = Zeroizing::new(String::with_capacity(
        letters + GENERATED_PASSPHRASE_WORDS - 1,
    ));
    for (position, index) in indexes.iter().enumerate() {
        if position > 0 {
            passphrase.push(' ');
        }
        passphrase.push_str(word(*index));
    }
    passphrase
}

/// [`GENERATED_PASSPHRASE_WORDS`] words drawn uniformly from the EFF large wordlist and joined by one space
/// (about 77.5 bits), always accepted by [`check_passphrase`]: a draw it refuses is zeroized and drawn again, at
/// most [`MAX_GENERATIONS`] times, then the source counts as failed. A failing source returns `Rng` and no
/// partial passphrase. The returned string is the caller's secret to wipe; zxcvbn's own copies are not wiped
/// (contract open point 10).
pub fn generate_passphrase(source: &mut dyn RandomSource) -> Result<String, VaultError> {
    for _ in 0..MAX_GENERATIONS {
        let indexes = word_indexes(source)?;
        let mut passphrase = join_words(&indexes);
        // A refusal (`TooWeak`; `TooShort` cannot happen: 6 words of 3 or more letters) means: draw again.
        if check_passphrase(&passphrase).is_ok() {
            return Ok(core::mem::take(&mut *passphrase));
        }
    }
    Err(VaultError::Rng)
}

#[cfg(test)]
mod tests;
