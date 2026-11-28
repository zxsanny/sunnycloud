//! Measurement helpers of PT-08-1 and PT-08-2 (AZ-3848): percentiles, the host and its hardware printed with every
//! result line, the verdict of a reference-hardware metric against its target and failure threshold (the PT-06 line
//! format), the peak of the database connections while a load runs, and the CPU time of the PostgreSQL processes
//! this host can see.
//!
//! The timing bounds count on REF-SRV only (`environment.md`, C-REF); elsewhere the cases print them as
//! `NOT-RUN(HW-REF)` and assert only what does not depend on the hardware.

use std::fmt::Debug;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sc_testdb::TestDb;
use tokio::task::JoinHandle;

/// Linux reports process CPU time in `USER_HZ` ticks, 100 per second on every supported kernel configuration.
const USER_HZ: f64 = 100.0;
const SAMPLE_EVERY: Duration = Duration::from_millis(100);
/// `ESRCH`: a process that exited between the `/proc` listing and the read of its `stat`.
const NO_SUCH_PROCESS: i32 = 3;

pub fn percentile(times: &mut [Duration], pct: usize) -> Duration {
    assert!(!times.is_empty(), "no samples");
    times.sort_unstable();
    times[(times.len() * pct / 100).min(times.len() - 1)]
}

/// The host with its CPU model, logical CPUs and memory, printed with every result line.
pub fn host() -> String {
    let name = match std::fs::read_to_string("/proc/sys/kernel/hostname") {
        Ok(name) => name.trim().to_owned(),
        Err(error) => format!("unknown host ({error})"),
    };
    let cpu = match std::fs::read_to_string("/proc/cpuinfo") {
        Ok(info) => format!(
            "{}, {} logical CPUs",
            proc_field(&info, "model name").unwrap_or("unknown CPU model"),
            logical_cpus(&info)
        ),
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

fn logical_cpus(cpuinfo: &str) -> usize {
    cpuinfo
        .lines()
        .filter(|line| line.starts_with("processor"))
        .count()
        .max(1)
}

fn proc_field<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines().find_map(|line| {
        let (field, value) = line.split_once(':')?;
        (field.trim() == key).then(|| value.trim())
    })
}

/// `PASS` at or below the target, `TARGET-MISSED` up to the failure threshold, `FAIL` above it.
pub fn verdict<T: PartialOrd>(value: &T, target: &T, fail: &T) -> &'static str {
    if value <= target {
        "PASS"
    } else if value <= fail {
        "TARGET-MISSED"
    } else {
        "FAIL"
    }
}

/// One report line of a REF-SRV metric where lower is better; the caller asserts after every line is printed.
pub fn report<T: PartialOrd + Debug>(case: &str, metric: &str, value: T, target: T, fail: T) {
    println!(
        "{case} {metric} {value:?}: {} (target {target:?}, fail above {fail:?})",
        verdict(&value, &target, &fail)
    );
}

/// One report line of a REF-SRV metric where higher is better (a rate).
pub fn report_rate(case: &str, metric: &str, value: f64, target: f64, fail: f64) {
    let verdict = if value >= target {
        "PASS"
    } else if value >= fail {
        "TARGET-MISSED"
    } else {
        "FAIL"
    };
    println!(
        "{case} {metric} {value:.0}/s: {verdict} (target {target:.0}/s, fail below {fail:.0}/s)"
    );
}

/// The largest number of server sessions on the test database seen every 100 ms until [`ConnectionPeak::stop`].
pub struct ConnectionPeak {
    stop: Arc<AtomicBool>,
    sampler: JoinHandle<i64>,
}

impl ConnectionPeak {
    /// Samples the sessions on `name`; the sampler itself connects to the `postgres` database, so it is not counted.
    pub fn start(name: &str) -> ConnectionPeak {
        let stop = Arc::new(AtomicBool::new(false));
        let db = TestDb {
            name: name.to_owned(),
        };
        let stopping = stop.clone();
        let sampler = tokio::spawn(async move {
            let mut peak = 0;
            let mut tick = tokio::time::interval(SAMPLE_EVERY);
            while !stopping.load(Ordering::SeqCst) {
                tick.tick().await;
                peak = peak.max(db.open_connections().await);
            }
            peak
        });
        ConnectionPeak { stop, sampler }
    }

    pub async fn stop(self) -> i64 {
        self.stop.store(true, Ordering::SeqCst);
        self.sampler.await.expect("the connection sampler ran")
    }
}

/// User plus system CPU time of every `postgres` process this host can see (`/proc/<pid>/stat` fields 14 and 15),
/// and how many there are; `None` when none is visible (the database runs on another host). A backend that exits
/// during a measurement takes its time with it, so the share is a lower bound when connections close meanwhile.
pub fn postgres_cpu() -> Option<(Duration, usize)> {
    let mut ticks = 0.0;
    let mut processes = 0;
    for entry in std::fs::read_dir("/proc").expect("list /proc") {
        let entry = entry.expect("a /proc entry");
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .bytes()
            .all(|byte| byte.is_ascii_digit())
        {
            continue;
        }
        let stat = match std::fs::read_to_string(entry.path().join("stat")) {
            Ok(stat) => stat,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    || error.raw_os_error() == Some(NO_SUCH_PROCESS) =>
            {
                continue;
            }
            Err(error) => panic!("read {}/stat: {error}", entry.path().display()),
        };
        let Some((head, after_name)) = stat.rsplit_once(") ") else {
            continue;
        };
        if !head.ends_with("(postgres") {
            continue;
        }
        let fields: Vec<&str> = after_name.split_whitespace().collect();
        // `after_name` starts at field 3 (state), so fields 14 and 15 are at indexes 11 and 12.
        ticks += fields[11..13]
            .iter()
            .map(|field| field.parse::<f64>().expect("a tick count"))
            .sum::<f64>();
        processes += 1;
    }
    (processes > 0).then(|| (Duration::from_secs_f64(ticks / USER_HZ), processes))
}

/// The share of all logical CPUs of this host that `cpu` is over `wall`.
pub fn cpu_share(cpu: Duration, wall: Duration) -> f64 {
    let cpus = match std::fs::read_to_string("/proc/cpuinfo") {
        Ok(info) => logical_cpus(&info),
        Err(error) => panic!("read /proc/cpuinfo: {error}"),
    };
    cpu.as_secs_f64() / (wall.as_secs_f64() * cpus as f64)
}

#[test]
fn a_metric_passes_at_its_target_misses_it_up_to_the_failure_threshold_and_fails_above() {
    // Arrange
    let (target, fail) = (Duration::from_millis(5), Duration::from_millis(20));

    // Act
    let verdicts = [5, 6, 20, 21].map(|ms| verdict(&Duration::from_millis(ms), &target, &fail));

    // Assert
    assert_eq!(verdicts, ["PASS", "TARGET-MISSED", "TARGET-MISSED", "FAIL"]);
}

#[test]
fn the_95th_percentile_of_100_samples_is_the_96th_smallest() {
    // Arrange
    let mut times: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();

    // Act
    let p95 = percentile(&mut times, 95);

    // Assert
    assert_eq!(p95, Duration::from_millis(96));
}
