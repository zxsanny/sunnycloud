//! What the performance cases PT-10-1..3 share: the reference-host rule, the release-image rule,
//! nearest-rank percentiles, and the verdict of a metric against its target and failure threshold.
//!
//! Every PT bound counts only on REF-CPU4 (`tests/environment.md`, Reference hardware and C-REF).
//! The perf run on that host sets `DECODER_REF_HOST=REF-CPU4`; then a metric above its failure
//! threshold fails the case. On any other host the same scenario runs, its functional assertions
//! hold, and each metric is printed and recorded with its verdict marked `NOT-RUN(HW-REF)`: an
//! informational number, never a pass of the bound.

use std::fs;
use std::time::Duration;

use crate::docker::docker_ok;
use crate::refs::record;

pub const REFERENCE_HOST: &str = "REF-CPU4";

/// True on the reference host of the decoder bounds (`DECODER_REF_HOST=REF-CPU4`).
pub fn on_reference_host() -> bool {
    std::env::var("DECODER_REF_HOST").is_ok_and(|host| host == REFERENCE_HOST)
}

/// A perf run measures the release image only (10 description section 13.4): the `test-stubs`
/// variant puts a stub process in front of every tool.
pub fn refuse_the_stub_variant(image: &str) {
    let variant = docker_ok(&[
        "image",
        "inspect",
        "--format",
        "{{index .Config.Labels \"org.sunnycloud.variant\"}}",
        image,
    ]);
    assert!(
        variant.is_empty() || variant == "<no value>",
        "{image} is the {variant} variant; a perf case runs on the release image only"
    );
}

/// CPU model, logical CPUs, memory and the load average of the host, for every perf record.
pub fn host_line() -> String {
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").expect("read /proc/cpuinfo");
    // Not every architecture names its model in /proc/cpuinfo (arm64 does not); the line is
    // informational, so it says `unknown` then.
    let model = cpuinfo
        .lines()
        .find_map(|line| line.strip_prefix("model name"))
        .and_then(|rest| rest.split_once(':'))
        .map_or("unknown", |(_, model)| model.trim());
    let cpus = cpuinfo
        .lines()
        .filter(|line| line.starts_with("processor"))
        .count();
    let memory = fs::read_to_string("/proc/meminfo")
        .expect("read /proc/meminfo")
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))
        .expect("MemTotal in /proc/meminfo")
        .trim()
        .to_owned();
    let load = fs::read_to_string("/proc/loadavg").expect("read /proc/loadavg");
    // Unset on every host but the reference host; the record then says so.
    let host = std::env::var("DECODER_REF_HOST").unwrap_or_else(|_| "not a reference host".into());
    format!(
        "host {host}: {model}, {cpus} logical CPUs, {memory} memory, load average {}",
        load.split_whitespace()
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
    )
}

/// The nearest-rank percentile `p` (0 to 100) of `samples`.
pub fn percentile(samples: &[Duration], p: u32) -> Duration {
    assert!(!samples.is_empty(), "no samples");
    let mut sorted = samples.to_vec();
    sorted.sort();
    let rank = (u64::from(p) * sorted.len() as u64).div_ceil(100).max(1);
    sorted[usize::try_from(rank).expect("a rank fits") - 1]
}

/// Which side of its target a metric must stay on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    /// At most the target; a value above the failure threshold fails.
    AtMost,
    /// At least the target; a value below the failure threshold, when there is one, fails.
    AtLeast,
}

/// One measured value with its target and, when the spec sets one, its failure threshold.
pub struct Metric {
    pub name: &'static str,
    pub value: f64,
    pub unit: &'static str,
    pub bound: Bound,
    pub target: f64,
    pub threshold: Option<f64>,
}

impl Metric {
    /// A metric that must stay at or below `target` and fails above `threshold`.
    pub fn at_most(
        name: &'static str,
        value: f64,
        unit: &'static str,
        target: f64,
        threshold: f64,
    ) -> Self {
        Self {
            name,
            value,
            unit,
            bound: Bound::AtMost,
            target,
            threshold: Some(threshold),
        }
    }

    /// A metric that must stay at or above `target`; `threshold` is the value it fails below.
    pub fn at_least(
        name: &'static str,
        value: f64,
        unit: &'static str,
        target: f64,
        threshold: Option<f64>,
    ) -> Self {
        Self {
            name,
            value,
            unit,
            bound: Bound::AtLeast,
            target,
            threshold,
        }
    }

    fn verdict(&self) -> &'static str {
        let (meets, fails) = match self.bound {
            Bound::AtMost => (
                self.value <= self.target,
                self.threshold.is_some_and(|limit| self.value > limit),
            ),
            Bound::AtLeast => (
                self.value >= self.target,
                self.threshold.is_some_and(|limit| self.value < limit),
            ),
        };
        if meets {
            "PASS"
        } else if fails {
            "FAIL"
        } else {
            "TARGET-MISSED"
        }
    }

    fn bounds_text(&self) -> String {
        let unit = self.unit;
        let (side, beyond) = match self.bound {
            Bound::AtMost => ("at most", "above"),
            Bound::AtLeast => ("at least", "below"),
        };
        let failure = self.threshold.map_or_else(
            || "no failure threshold".to_owned(),
            |limit| format!("failure {beyond} {limit} {unit}"),
        );
        format!("target {side} {} {unit}, {failure}", self.target)
    }
}

/// Prints and records one line per metric with its verdict, then, on the reference host only,
/// fails when a metric is beyond its failure threshold.
pub fn judge(id: &str, metrics: &[Metric]) {
    let reference = on_reference_host();
    let lines: Vec<String> = metrics
        .iter()
        .map(|metric| {
            let verdict = if reference {
                metric.verdict().to_owned()
            } else {
                format!("{} on this host, NOT-RUN(HW-REF)", metric.verdict())
            };
            format!(
                "{}: {:.3} {} ({}): {verdict}",
                metric.name,
                metric.value,
                metric.unit,
                metric.bounds_text()
            )
        })
        .collect();
    record(id, &format!("{}\n  {}", host_line(), lines.join("\n  ")));
    if reference {
        let failed: Vec<&str> = metrics
            .iter()
            .filter(|metric| metric.verdict() == "FAIL")
            .map(|metric| metric.name)
            .collect();
        assert!(
            failed.is_empty(),
            "{id} on {REFERENCE_HOST}: {failed:?} beyond the failure threshold"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_rank_p95_of_100_samples_is_the_95th() {
        // Arrange
        let samples: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();

        // Act
        let p95 = percentile(&samples, 95);

        // Assert
        assert_eq!(p95, Duration::from_millis(95));
    }

    #[test]
    fn the_nearest_rank_p95_of_20_samples_is_the_19th() {
        // Arrange
        let samples: Vec<Duration> = (1..=20).map(Duration::from_millis).collect();

        // Act
        let p95 = percentile(&samples, 95);

        // Assert
        assert_eq!(p95, Duration::from_millis(19));
    }

    #[test]
    fn a_value_between_target_and_threshold_misses_the_target_only() {
        // Arrange
        let metric = |value| Metric::at_most("pair p95", value, "s", 0.6, 2.0);

        // Act
        let verdicts = [
            metric(0.6).verdict(),
            metric(1.2).verdict(),
            metric(2.01).verdict(),
        ];

        // Assert
        assert_eq!(verdicts, ["PASS", "TARGET-MISSED", "FAIL"]);
    }

    #[test]
    fn a_lower_bound_without_a_failure_threshold_never_fails() {
        // Arrange
        let metric = |value| Metric::at_least("smallest gap", value, "s", 4.5, None);

        // Act
        let verdicts = [metric(4.5).verdict(), metric(0.1).verdict()];

        // Assert
        assert_eq!(verdicts, ["PASS", "TARGET-MISSED"]);
    }

    #[test]
    fn a_lower_bound_fails_below_its_threshold() {
        // Arrange
        let metric = |value| Metric::at_least("rate", value, "jobs/s", 5.0, Some(3.0));

        // Act
        let verdicts = [metric(4.0).verdict(), metric(2.9).verdict()];

        // Assert
        assert_eq!(verdicts, ["TARGET-MISSED", "FAIL"]);
    }
}
