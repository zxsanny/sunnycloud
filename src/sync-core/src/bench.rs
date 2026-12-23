//! MEASURING ONLY (AZ-4785), never merged: wall time per step, printed to stderr as `BENCH` lines.
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static SUMS: Mutex<BTreeMap<&'static str, (u64, Duration, Duration)>> = Mutex::new(BTreeMap::new());

pub fn add(name: &'static str, since: Instant) {
    let took = since.elapsed();
    let mut sums = SUMS.lock().unwrap_or_else(|e| e.into_inner());
    let sum = sums.entry(name).or_default();
    *sum = (sum.0 + 1, sum.1 + took, sum.2.max(took));
}

pub fn mark(name: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    eprintln!("BENCH mark {now:.4} {name}");
}

pub fn dump(label: &str) {
    let sums = std::mem::take(&mut *SUMS.lock().unwrap_or_else(|e| e.into_inner()));
    for (name, (n, sum, max)) in sums {
        eprintln!(
            "BENCH sum {label} {name} {n} {:.4} {:.4}",
            sum.as_secs_f64(),
            max.as_secs_f64()
        );
    }
}
