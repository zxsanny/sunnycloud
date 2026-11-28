//! Host-side helpers of the harness: the seccomp profile, removing trees the runner wrote into, reading
//! the memory of the runner from the host's `/proc`, and reading a container's cgroup CPU and memory.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

pub fn seccomp_profile() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../deploy/seccomp/decoder.json")
        .canonicalize()
        .expect("deploy/seccomp/decoder.json exists")
}

/// Removes a tree the runner may have written into: the host removes what it owns; a directory the
/// runner made itself (`work/` after a killed container) needs the image's own user 0.
pub fn remove_tree(path: &Path, image: &str) {
    if !path.exists() || fs::remove_dir_all(path).is_ok() {
        return;
    }
    let parent = path.parent().expect("a tree has a parent");
    let name = path
        .file_name()
        .expect("a tree has a name")
        .to_string_lossy();
    let helper = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--label",
            "sunnycloud-suite=h3",
            "--network",
            "none",
            "--user",
            "0",
        ])
        .args(["--entrypoint", "rm", "--volume"])
        .arg(format!("{}:/volume", parent.display()))
        .args([image, "-rf", "--", &format!("/volume/{name}")])
        .output()
        .expect("run the cleanup helper");
    assert!(
        helper.status.success() && !path.exists(),
        "cannot remove {}: {}",
        path.display(),
        String::from_utf8_lossy(&helper.stderr)
    );
}

/// The peak resident memory (`VmHWM`, bytes) of a process, read from the host's `/proc`; `None` once the
/// process is gone.
pub fn peak_rss(pid: u32) -> Option<u64> {
    status_bytes(pid, "VmHWM:")
}

/// The resident memory (`VmRSS`, bytes) of a process now, from the host's `/proc`.
pub fn rss(pid: u32) -> Option<u64> {
    status_bytes(pid, "VmRSS:")
}

fn status_bytes(pid: u32, field: &str) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kib: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix(field))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(kib * 1024)
}

/// Samples [`peak_rss`] on a thread until the process ends; the last reading is the peak before the exit.
pub struct RssWatch {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: thread::JoinHandle<u64>,
}

impl RssWatch {
    pub fn start(pid: u32) -> Self {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = std::sync::Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let mut peak = 0;
            while !flag.load(std::sync::atomic::Ordering::SeqCst) {
                match peak_rss(pid) {
                    Some(now) => peak = peak.max(now),
                    None => break,
                }
                thread::sleep(Duration::from_millis(1));
            }
            peak
        });
        Self { stop, thread }
    }

    pub fn peak(self) -> u64 {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.thread.join().expect("the RSS watch thread")
    }
}

/// The cgroup v2 directories a container's cgroup can have: under the systemd driver (Docker's
/// default on systemd hosts), then under the cgroupfs driver. Between a stop and the restart neither
/// exists.
fn cgroup_dirs(container: &str) -> [PathBuf; 2] {
    let id = crate::docker::docker_ok(&["inspect", "--format", "{{.Id}}", container]);
    [
        PathBuf::from(format!("/sys/fs/cgroup/system.slice/docker-{id}.scope")),
        PathBuf::from(format!("/sys/fs/cgroup/docker/{id}")),
    ]
}

/// The CPU time the container's processes have used (`usage_usec` of `cpu.stat`).
fn cpu_used(dirs: &[PathBuf]) -> Duration {
    let stat = dirs
        .iter()
        .find_map(|dir| fs::read_to_string(dir.join("cpu.stat")).ok())
        .expect("the container's cpu.stat");
    let micros = stat
        .lines()
        .find_map(|line| line.strip_prefix("usage_usec "))
        .and_then(|value| value.trim().parse().ok())
        .expect("usage_usec in cpu.stat");
    Duration::from_micros(micros)
}

/// The CPU time the processes of a running container have used so far (cgroup `cpu.stat`).
pub fn cpu_time(container: &str) -> Duration {
    cpu_used(&cgroup_dirs(container))
}

/// How long after `since` the container's CPU was idle: the end of the first 200 ms window, counted
/// from `since`, in which its processes used under a quarter of one CPU. Gives up after 10 s.
pub fn idle_after(container: &str, since: Instant) -> Duration {
    const WINDOW: Duration = Duration::from_millis(200);
    let dirs = cgroup_dirs(container);
    let mut used = cpu_used(&dirs);
    loop {
        thread::sleep(WINDOW);
        let now = cpu_used(&dirs);
        if now.saturating_sub(used) < WINDOW / 4 {
            return since.elapsed();
        }
        used = now;
        assert!(
            since.elapsed() < Duration::from_secs(10),
            "the container's CPU is still busy 10 s later"
        );
    }
}

/// Samples the cgroup v2 memory of a container on a thread until stopped (or dropped): `memory.peak`
/// and the `oom_kill` count of `memory.events`. A restart gives the container a new cgroup that
/// starts from zero, so the result is the largest value seen across instances (sampled every 2 ms).
pub struct CgroupWatch {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<thread::JoinHandle<CgroupPeak>>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CgroupPeak {
    /// `None` when no cgroup directory of the container was found (another cgroup layout).
    pub memory_bytes: Option<u64>,
    pub oom_kills: u64,
}

impl CgroupWatch {
    pub fn start(container: &str) -> Self {
        let dirs = cgroup_dirs(container);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = std::sync::Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let mut peak = CgroupPeak::default();
            while !flag.load(std::sync::atomic::Ordering::SeqCst) {
                for dir in &dirs {
                    // Absent between a stop and the restart, or under the other driver.
                    if let Ok(text) = fs::read_to_string(dir.join("memory.peak"))
                        && let Ok(bytes) = text.trim().parse::<u64>()
                    {
                        peak.memory_bytes = Some(peak.memory_bytes.unwrap_or(0).max(bytes));
                    }
                    if let Ok(events) = fs::read_to_string(dir.join("memory.events")) {
                        let kills = events
                            .lines()
                            .find_map(|line| line.strip_prefix("oom_kill "))
                            .and_then(|count| count.trim().parse().ok())
                            .unwrap_or(0);
                        peak.oom_kills = peak.oom_kills.max(kills);
                    }
                }
                thread::sleep(Duration::from_millis(2));
            }
            peak
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    pub fn stop(mut self) -> CgroupPeak {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.thread
            .take()
            .expect("the thread runs until stopped")
            .join()
            .expect("the cgroup watch thread")
    }
}

impl Drop for CgroupWatch {
    /// A watch dropped without `stop` (a failed assertion) still ends its thread.
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            // The thread only reads files; a panic in it has nothing left to report.
            thread.join().unwrap_or_default();
        }
    }
}
