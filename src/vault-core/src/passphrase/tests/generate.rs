//! `generate_passphrase` end to end (AZ-4008 AC-3, AC-4, AC-5): drawn indexes, the embedded list, one space between
//! words, the strength check with its redraw, and failing sources.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use super::word_list::published_words;
use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Index of every word of the published list, to read a generated passphrase back into word indexes.
fn index_by_word() -> BTreeMap<&'static str, u16> {
    published_words().into_iter().zip(0u16..).collect()
}

/// A 32-bit draw that `word_index` accepts and maps to `index`: the smallest `v` with
/// `v * 7,776 >= index * 2^32 + 2,560`, so the high product half is `index` and the low half is not rejected.
fn draw_for(index: u16) -> u32 {
    let target = (u64::from(index) << 32) + u64::from(REJECT_BELOW);
    target.div_ceil(PASSPHRASE_WORD_LIST_LEN as u64) as u32
}

/// Indexes 0, 1,000, 2,000, 3,000, 4,000 and 7,775 and their words, read from the published file.
const SPREAD_INDEXES: [u16; GENERATED_PASSPHRASE_WORDS] = [0, 1_000, 2_000, 3_000, 4_000, 7_775];
const SPREAD_PASSPHRASE: &str = "abacus cherub driver greedless motivate zoom";

/// Six times the last word: what a source stuck on `u32::MAX` produces.
const SIX_TIMES_ZOOM: &str = "zoom zoom zoom zoom zoom zoom";

#[test]
fn generate_passphrase_joins_the_drawn_words_with_one_space() {
    // Arrange
    let draws = SPREAD_INDEXES.map(draw_for);
    let mut source = Draws::new(&draws);

    // Act
    let passphrase = generate_passphrase(&mut source);

    // Assert
    assert_eq!(
        (passphrase.as_deref(), source.used),
        (Ok(SPREAD_PASSPHRASE), GENERATED_PASSPHRASE_WORDS)
    );
}

#[test]
fn six_equal_words_are_refused_by_the_check() {
    // Arrange
    let indexes = [7_775u16; GENERATED_PASSPHRASE_WORDS];

    // Act
    let joined = join_words(&indexes);
    let verdict = check_passphrase(&joined);

    // Assert
    assert_eq!(
        (joined.as_str(), verdict),
        (SIX_TIMES_ZOOM, Err(VaultError::TooWeak))
    );
}

#[test]
fn generate_passphrase_draws_again_when_the_check_refuses() {
    // Arrange: six maximal draws (refused, `SIX_TIMES_ZOOM`), then six accepted words.
    let mut draws = alloc::vec![u32::MAX; GENERATED_PASSPHRASE_WORDS];
    draws.extend(SPREAD_INDEXES.map(draw_for));
    let mut source = Draws::new(&draws);

    // Act
    let passphrase = generate_passphrase(&mut source);

    // Assert
    assert_eq!(
        (passphrase.as_deref(), source.used),
        (Ok(SPREAD_PASSPHRASE), 2 * GENERATED_PASSPHRASE_WORDS)
    );
}

/// AC-4, maximal source: every draw is `u32::MAX`, a valid index (7,775, the last word); six equal words are
/// refused, so after the redraw cap the source counts as failed.
#[test]
fn maximal_source_draws_the_last_word_until_the_cap_then_returns_rng() {
    // Arrange
    let mut maximal = ConstantSource {
        byte: 0xFF,
        fills: 0,
    };

    // Act
    let passphrase = generate_passphrase(&mut maximal);

    // Assert: 4 draws of 6 words, the cap `vault_core_api.md` states (`MAX_GENERATIONS`).
    assert_eq!((passphrase, maximal.fills), (Err(VaultError::Rng), 24));
}

/// AC-3.
#[test]
fn ten_thousand_seeded_passphrases_are_six_list_words_that_pass_the_check() {
    // Arrange
    let generations = 10_000usize;
    let mut source = SeededSource::new(42);
    let index_of = index_by_word();

    // Act
    let passphrases: Vec<String> = (0..generations)
        .map(|_| generate_passphrase(&mut source).expect("the seeded source never fails"))
        .collect();
    let not_six_list_words = passphrases
        .iter()
        .filter(|passphrase| {
            let indexes: Option<Vec<u16>> = passphrase
                .split(' ')
                .map(|word| index_of.get(word).copied())
                .collect();
            !indexes.is_some_and(|found| {
                found.len() == GENERATED_PASSPHRASE_WORDS
                    && found
                        .iter()
                        .all(|index| usize::from(*index) < PASSPHRASE_WORD_LIST_LEN)
            })
        })
        .count();
    let refused = passphrases
        .iter()
        .filter(|passphrase| check_passphrase(passphrase).is_err())
        .count();
    let distinct: BTreeSet<&str> = passphrases.iter().map(String::as_str).collect();

    // Assert
    assert_eq!(
        (not_six_list_words, refused, distinct.len()),
        (0, 0, generations)
    );
}

/// AC-4 through the draw, the word lookup and the joining of `generate_passphrase`: 777,600 words (129,600
/// passphrases) read back from the joined text into indexes are uniform. The strength check, the one step of
/// `generate_passphrase` not on this path, is left out: it refuses none of AC-3's 10,000 (about 1.6 * 10^-15 per
/// draw) and 129,600 zxcvbn runs take 155 to 170 s, over IT-19-9's 60 s. The whole `generate_passphrase` path was
/// measured once on the same seed (2026-11-29): chi-square 7,712.9, p = 0.6893.
#[test]
fn drawn_and_joined_words_have_no_bias_by_chi_square() {
    // Arrange
    let words = 777_600usize;
    let mut source = SeededSource::new(77);
    let index_of = index_by_word();
    let mut counts = alloc::vec![0u32; PASSPHRASE_WORD_LIST_LEN];
    let mut not_in_list = 0usize;

    // Act
    for _ in 0..words / GENERATED_PASSPHRASE_WORDS {
        let indexes = word_indexes(&mut source).expect("the seeded source never fails");
        let passphrase = join_words(&indexes);
        for word in passphrase.split(' ') {
            match index_of.get(word) {
                Some(index) => counts[usize::from(*index)] += 1,
                None => not_in_list += 1,
            }
        }
    }
    let counted: u32 = counts.iter().sum();
    let expected = words as f64 / PASSPHRASE_WORD_LIST_LEN as f64;
    let statistic = chi_square(&counts, expected);
    let p_value = chi_square_p_value(statistic, (PASSPHRASE_WORD_LIST_LEN - 1) as f64);
    std::println!("joined words: chi-square {statistic:.1}, df 7775, p = {p_value:.4}");

    // Assert
    assert_eq!((counted as usize, not_in_list), (words, 0));
    assert!(
        p_value > 0.001,
        "chi-square {statistic:.1} over {} bins, p = {p_value:.4}",
        PASSPHRASE_WORD_LIST_LEN
    );
}

/// AC-5.
#[test]
fn generate_passphrase_failing_source_returns_rng() {
    // Arrange
    let mut failing = FailsAfter {
        inner: SeededSource::new(1),
        good: 0,
    };

    // Act
    let passphrase = generate_passphrase(&mut failing);

    // Assert
    assert_eq!(passphrase, Err(VaultError::Rng));
}

/// AC-5: three words drawn, then the source fails; nothing of the three is returned.
#[test]
fn generate_passphrase_source_failing_after_three_words_returns_only_rng() {
    // Arrange
    let mut failing = FailsAfter {
        inner: SeededSource::new(1),
        good: 3,
    };

    // Act
    let passphrase = generate_passphrase(&mut failing);

    // Assert
    assert_eq!(passphrase, Err(VaultError::Rng));
}

/// AC-5 during a redraw: the refused first passphrase is not returned when the source fails afterwards.
#[test]
fn generate_passphrase_source_failing_during_a_redraw_returns_rng() {
    // Arrange: six maximal draws (refused), then the source fails.
    let draws = [u32::MAX; GENERATED_PASSPHRASE_WORDS];
    let mut source = Draws::new(&draws);

    // Act
    let passphrase = generate_passphrase(&mut source);

    // Assert
    assert_eq!(
        (passphrase, source.used),
        (Err(VaultError::Rng), GENERATED_PASSPHRASE_WORDS)
    );
}
