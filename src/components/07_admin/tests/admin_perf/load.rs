//! Measurement helpers of the PT-07 scenarios (copied from 06's `share_perf/load.rs`, which another crate's test
//! tree cannot share): percentiles, the host and its hardware printed with every result line.

use std::time::Duration;

pub fn percentile(times: &mut [Duration], pct: usize) -> Duration {
    assert!(!times.is_empty(), "no samples");
    times.sort_unstable();
    times[(times.len() * pct / 100).min(times.len() - 1)]
}

/// The host the numbers were taken on with its CPU model, logical CPUs and memory (`tests/environment.md`,
/// REF-SRV).
pub fn host() -> String {
    let name = match std::fs::read_to_string("/proc/sys/kernel/hostname") {
        Ok(name) => name.trim().to_owned(),
        Err(error) => format!("unknown host ({error})"),
    };
    let cpu = match std::fs::read_to_string("/proc/cpuinfo") {
        Ok(info) => {
            let model = proc_field(&info, "model name").unwrap_or("unknown CPU model");
            let logical = info
                .lines()
                .filter(|line| line.starts_with("processor"))
                .count();
            format!("{model}, {logical} logical CPUs")
        }
        Err(error) => format!("unknown CPU ({error})"),
    };
    let memory = match std::fs::read_to_string("/proc/meminfo") {
        Ok(info) => proc_field(&info, "MemTotal")
            .unwrap_or("unknown")
            .to_owned(),
        Err(error) => format!("unknown ({error})"),
    };
    format!("{name} ({cpu}, memory {memory})")
}

/// The value of the first `key: value` line of a `/proc` file.
fn proc_field<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines().find_map(|line| {
        let (field, value) = line.split_once(':')?;
        (field.trim() == key).then(|| value.trim())
    })
}
