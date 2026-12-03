//! Pearson's chi-square goodness-of-fit test of byte values against the uniform distribution (ST-06-2). The
//! critical value is the Wilson–Hilferty approximation of the chi-square quantile, which is within 0.1 of the
//! table value at 255 degrees of freedom.

/// The standard normal quantile at 1 - 0.001: uniformity is rejected at p = 0.001.
const Z_AT_P_0_001: f64 = 3.090_232_306;
const BINS: usize = 256;

/// The chi-square statistic of `bytes` against 256 equally likely values.
pub fn statistic(bytes: &[u8]) -> f64 {
    let mut counts = [0u64; BINS];
    for byte in bytes {
        counts[usize::from(*byte)] += 1;
    }
    let expected = bytes.len() as f64 / BINS as f64;
    counts
        .iter()
        .map(|count| {
            let delta = *count as f64 - expected;
            delta * delta / expected
        })
        .sum()
}

/// The chi-square value that `degrees` degrees of freedom exceed with probability 0.001.
pub fn critical_value(degrees: f64) -> f64 {
    let term = 2.0 / (9.0 * degrees);
    degrees * (1.0 - term + Z_AT_P_0_001 * term.sqrt()).powi(3)
}

/// Whether the test does not reject uniformity of `bytes` at p = 0.001.
pub fn uniform_not_rejected(bytes: &[u8]) -> bool {
    statistic(bytes) <= critical_value((BINS - 1) as f64)
}
