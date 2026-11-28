//! Passphrase policy (19 §3, RESTRICT-33): a vault passphrase has at least 12 characters and zxcvbn score 4,
//! or is generated. Behind the `passphrase-policy` feature because of the zxcvbn dictionary's WASM size (19
//! risk 5). Word choice for generated passphrases draws only from the injected [`RandomSource`].

use zeroize::Zeroizing;

use crate::constants::{
    GENERATED_PASSPHRASE_WORDS, PASSPHRASE_MIN_CHARS, PASSPHRASE_MIN_ZXCVBN_SCORE,
    PASSPHRASE_WORD_LIST_LEN,
};
use crate::{RandomSource, VaultError};

/// Refuses a passphrase shorter than [`PASSPHRASE_MIN_CHARS`] characters (`TooShort`) or scoring below
/// [`PASSPHRASE_MIN_ZXCVBN_SCORE`] on zxcvbn (`TooWeak`). Length counts Unicode scalar values (Rust `char`s),
/// not bytes, on the input as given: no normalisation (contract open point 3). zxcvbn reads only the first 100
/// characters and runs with no user inputs.
pub fn check_passphrase(passphrase: &str) -> Result<(), VaultError> {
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

/// `2^32 mod 7,776` (2^32 = 552,336 * 7,776 + 2,560): a 32-bit draw whose low product half falls below it is one
/// of the surplus values that would favour some indexes, so it is rejected (Lemire, "Fast random integer
/// generation in an interval", 2019).
const REJECT_BELOW: u32 = ((1u64 << 32) % PASSPHRASE_WORD_LIST_LEN as u64) as u32;
/// Consecutive rejected draws after which the source counts as failed (`Rng`). An honest source is rejected with
/// probability 2,560 / 2^32 per draw, so 8 in a row happen with probability below 10^-49; a source stuck on a
/// rejected value (all zero bytes, for one) would otherwise loop forever.
const MAX_DRAWS_PER_WORD: usize = 8;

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
/// `Rng` and nothing else. The joining of words from the fixed list waits for the list to be named (AZ-4008
/// flagged concern 1); `generate_passphrase` is this plus that lookup.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "generate_passphrase calls it once the owner names the 7,776-word list (AZ-4008)"
    )
)]
fn word_indexes(
    source: &mut dyn RandomSource,
) -> Result<Zeroizing<[u16; GENERATED_PASSPHRASE_WORDS]>, VaultError> {
    let mut indexes = Zeroizing::new([0u16; GENERATED_PASSPHRASE_WORDS]);
    for slot in indexes.iter_mut() {
        *slot = word_index(source)?;
    }
    Ok(indexes)
}

#[cfg(test)]
mod tests;
