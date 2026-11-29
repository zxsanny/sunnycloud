//! IT-19-9 at crate level (AZ-4008): `check_passphrase` and the word-index draw here, `generate_passphrase` in
//! `generate`, the embedded word list in `word_list`. The fixtures' scores were checked against the reference
//! implementation (Dropbox zxcvbn 4.4.2, npm) and zxcvbn-rs 3.1.1, the linked one: same score and same guesses in
//! both.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod generate;
mod word_list;

/// 11 characters; zxcvbn score 4 in both implementations, so only the length rule refuses it.
const ELEVEN_CHARS: &str = "Xk9#mQ2$vL7";
/// 12 characters, two dictionary words and one more; score 3 (10^8.16 guesses) in both implementations.
const SCORE_THREE: &str = "bluehousecar";
/// 12 characters; score 4 (10^12 guesses) in both implementations.
const SCORE_FOUR: &str = "qZ7!vR2#pL9@";
/// 12 emoji outside the Basic Multilingual Plane: 12 characters, 48 UTF-8 bytes; score 4 in both.
const TWELVE_EMOJI: &str = "🦊🌵🎈🧲🍉🛶🦉🌋🎻🧊🪁🐙";

/// Deterministic test stream: BLAKE3 in keyed XOF mode under a one-byte seed.
struct SeededSource(blake3::OutputReader);

impl SeededSource {
    fn new(seed: u8) -> Self {
        Self(blake3::Hasher::new_keyed(&[seed; 32]).finalize_xof())
    }
}

impl RandomSource for SeededSource {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        self.0.fill(dest);
        Ok(())
    }
}

/// Repeats one byte, e.g. 0xFF: every 32-bit draw is `u32::MAX`.
struct ConstantSource {
    byte: u8,
    fills: usize,
}

impl RandomSource for ConstantSource {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        self.fills += 1;
        dest.fill(self.byte);
        Ok(())
    }
}

/// Serves the listed 32-bit draws (little-endian, 4-byte fills) in turn, then fails.
struct Draws<'a> {
    values: &'a [u32],
    used: usize,
}

impl<'a> Draws<'a> {
    fn new(values: &'a [u32]) -> Self {
        Self { values, used: 0 }
    }
}

impl RandomSource for Draws<'_> {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        let value = self.values.get(self.used).ok_or(VaultError::Rng)?;
        dest.copy_from_slice(&value.to_le_bytes());
        self.used += 1;
        Ok(())
    }
}

/// Serves `good` fills from a seeded stream, then fails every call.
struct FailsAfter {
    inner: SeededSource,
    good: usize,
}

impl RandomSource for FailsAfter {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        if self.good == 0 {
            return Err(VaultError::Rng);
        }
        self.good -= 1;
        self.inner.fill(dest)
    }
}

/// Upper tail of the standard normal distribution (Abramowitz and Stegun 7.1.26, error below 1.5e-7).
fn normal_upper_tail(z: f64) -> f64 {
    if z < 0.0 {
        return 1.0 - normal_upper_tail(-z);
    }
    let x = z / core::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    0.5 * poly * (-x * x).exp()
}

/// p-value of a chi-square statistic with `df` degrees of freedom (Wilson-Hilferty normal approximation).
fn chi_square_p_value(statistic: f64, df: f64) -> f64 {
    let spread = 2.0 / (9.0 * df);
    let z = ((statistic / df).cbrt() - (1.0 - spread)) / spread.sqrt();
    normal_upper_tail(z)
}

fn chi_square(counts: &[u32], expected: f64) -> f64 {
    counts
        .iter()
        .map(|count| {
            let delta = f64::from(*count) - expected;
            delta * delta / expected
        })
        .sum()
}

#[test]
fn check_passphrase_eleven_characters_is_too_short() {
    // Arrange
    let passphrase = ELEVEN_CHARS;

    // Act
    let verdict = check_passphrase(passphrase);

    // Assert
    assert_eq!(verdict, Err(VaultError::TooShort));
}

#[test]
fn check_passphrase_empty_is_too_short() {
    // Arrange
    let passphrase = "";

    // Act
    let verdict = check_passphrase(passphrase);

    // Assert
    assert_eq!(verdict, Err(VaultError::TooShort));
}

#[test]
fn check_passphrase_twelve_emoji_count_as_twelve_characters() {
    // Arrange
    let passphrase = TWELVE_EMOJI;

    // Act
    let verdict = check_passphrase(passphrase);

    // Assert
    assert_eq!(
        (passphrase.chars().count(), passphrase.len()),
        (PASSPHRASE_MIN_CHARS, 48)
    );
    assert_eq!(verdict, Ok(()));
}

#[test]
fn check_passphrase_score_three_is_too_weak() {
    // Arrange
    let passphrase = SCORE_THREE;

    // Act
    let verdict = check_passphrase(passphrase);

    // Assert
    assert_eq!(verdict, Err(VaultError::TooWeak));
}

#[test]
fn check_passphrase_score_four_is_accepted() {
    // Arrange
    let passphrase = SCORE_FOUR;

    // Act
    let verdict = check_passphrase(passphrase);

    // Assert
    assert_eq!(verdict, Ok(()));
}

/// Guards the fixtures: a zxcvbn upgrade that changes a recorded score fails here, not as a policy change.
#[test]
fn fixtures_keep_their_reference_scores_and_lengths() {
    // Arrange
    let fixtures = [
        (ELEVEN_CHARS, 11, 4),
        (SCORE_THREE, 12, 3),
        (SCORE_FOUR, 12, 4),
        (TWELVE_EMOJI, 12, 4),
    ];

    // Act
    let measured: Vec<(usize, u8)> = fixtures
        .iter()
        .map(|(text, _, _)| {
            let score = u8::from(zxcvbn::zxcvbn(text, &[]).score());
            (text.chars().count(), score)
        })
        .collect();

    // Assert
    let recorded: Vec<(usize, u8)> = fixtures
        .iter()
        .map(|(_, chars, score)| (*chars, *score))
        .collect();
    assert_eq!(measured, recorded);
}

#[test]
fn word_index_draws_have_no_bias_by_chi_square() {
    // Arrange
    let draws = 777_600usize;
    let mut source = SeededSource::new(19);
    let mut counts = alloc::vec![0u32; PASSPHRASE_WORD_LIST_LEN];

    // Act
    for _ in 0..draws {
        let index = word_index(&mut source).expect("the seeded source never fails");
        counts[usize::from(index)] += 1;
    }
    let expected = draws as f64 / PASSPHRASE_WORD_LIST_LEN as f64;
    let statistic = chi_square(&counts, expected);
    let p_value = chi_square_p_value(statistic, (PASSPHRASE_WORD_LIST_LEN - 1) as f64);
    std::println!("chi-square {statistic:.1}, df 7775, p = {p_value:.4}");

    // Assert
    assert!(
        p_value > 0.001,
        "chi-square {statistic:.1} over {} bins, p = {p_value:.4}",
        PASSPHRASE_WORD_LIST_LEN
    );
}

#[test]
fn chi_square_check_rejects_a_modulo_biased_draw() {
    // Arrange: the biased mapping `u16 % 7,776` favours the first 3,328 indexes (9 values each, not 8).
    let draws = 777_600usize;
    let mut source = SeededSource::new(19);
    let mut counts = alloc::vec![0u32; PASSPHRASE_WORD_LIST_LEN];

    // Act
    for _ in 0..draws {
        let mut bytes = [0u8; 2];
        source
            .fill(&mut bytes)
            .expect("the seeded source never fails");
        counts[usize::from(u16::from_le_bytes(bytes)) % PASSPHRASE_WORD_LIST_LEN] += 1;
    }
    let expected = draws as f64 / PASSPHRASE_WORD_LIST_LEN as f64;
    let statistic = chi_square(&counts, expected);
    let p_value = chi_square_p_value(statistic, (PASSPHRASE_WORD_LIST_LEN - 1) as f64);
    std::println!("biased: chi-square {statistic:.1}, df 7775, p = {p_value:.2e}");

    // Assert
    assert!(p_value < 0.001, "the biased draw passed, p = {p_value}");
}

#[test]
fn word_index_maximal_source_gives_the_last_valid_index() {
    // Arrange
    let mut maximal = ConstantSource {
        byte: 0xFF,
        fills: 0,
    };

    // Act
    let indexes = word_indexes(&mut maximal);

    // Assert
    assert_eq!(
        indexes.map(|found| *found),
        Ok([7_775u16; GENERATED_PASSPHRASE_WORDS])
    );
    assert_eq!(maximal.fills, GENERATED_PASSPHRASE_WORDS);
}

#[test]
fn reject_threshold_is_the_surplus_of_two_to_the_32_over_the_list_length() {
    // Arrange: 2^32 = 552,336 * 7,776 + 2,560.
    let surplus = 4_294_967_296u64 - 552_336 * 7_776;

    // Act
    let threshold = u64::from(REJECT_BELOW);

    // Assert
    assert_eq!(threshold, surplus);
}

#[test]
fn word_index_rejects_a_zero_draw_and_takes_the_next() {
    // Arrange: low product half of 0 is 0 < 2,560.
    let mut source = Draws::new(&[0, u32::MAX]);

    // Act
    let index = word_index(&mut source);

    // Assert
    assert_eq!((index, source.used), (Ok(7_775), 2));
}

/// Low halves are multiples of 32 (7,776 = 32 * 243), so 2,528 is the largest one below the threshold: a threshold
/// of 2,528 or less accepts this draw and fails here.
#[test]
fn word_index_rejects_the_largest_low_half_below_the_threshold() {
    // Arrange
    let draw = 88_373_813u32;
    let draws = [draw, u32::MAX];
    let mut source = Draws::new(&draws);

    // Act
    let split = split_draw(draw);
    let index = word_index(&mut source);

    // Assert
    assert_eq!(split, (160, 2_528));
    assert_eq!((index, source.used), (Ok(7_775), 2));
}

/// A threshold above 2,560 rejects this draw and fails here.
#[test]
fn word_index_accepts_a_low_half_equal_to_the_threshold() {
    // Arrange
    let draw = 133_665_392u32;
    let draws = [draw];
    let mut source = Draws::new(&draws);

    // Act
    let split = split_draw(draw);
    let index = word_index(&mut source);

    // Assert
    assert_eq!(split, (242, 2_560));
    assert_eq!((index, source.used), (Ok(242), 1));
}

#[test]
fn word_index_source_stuck_on_a_rejected_value_returns_rng() {
    // Arrange
    let mut zeros = ConstantSource {
        byte: 0x00,
        fills: 0,
    };

    // Act
    let index = word_index(&mut zeros);

    // Assert
    assert_eq!(
        (index, zeros.fills),
        (Err(VaultError::Rng), MAX_DRAWS_PER_WORD)
    );
}

#[test]
fn word_indexes_failing_source_returns_rng() {
    // Arrange
    let mut failing = FailsAfter {
        inner: SeededSource::new(1),
        good: 0,
    };

    // Act
    let indexes = word_indexes(&mut failing);

    // Assert
    assert_eq!(indexes.map(|found| *found), Err(VaultError::Rng));
}

#[test]
fn word_indexes_source_failing_after_three_words_returns_only_rng() {
    // Arrange
    let mut failing = FailsAfter {
        inner: SeededSource::new(1),
        good: 3,
    };

    // Act
    let indexes = word_indexes(&mut failing);

    // Assert
    assert_eq!(indexes.map(|found| *found), Err(VaultError::Rng));
}

#[test]
fn ten_thousand_seeded_generations_have_valid_distinct_indexes() {
    // Arrange
    let generations = 10_000usize;
    let mut source = SeededSource::new(42);

    // Act
    let drawn: Vec<[u16; GENERATED_PASSPHRASE_WORDS]> = (0..generations)
        .map(|_| *word_indexes(&mut source).expect("the seeded source never fails"))
        .collect();
    let distinct: BTreeSet<[u16; GENERATED_PASSPHRASE_WORDS]> = drawn.iter().copied().collect();

    // Assert
    assert!(
        drawn
            .iter()
            .flatten()
            .all(|index| usize::from(*index) < PASSPHRASE_WORD_LIST_LEN)
    );
    assert_eq!(distinct.len(), generations);
}
