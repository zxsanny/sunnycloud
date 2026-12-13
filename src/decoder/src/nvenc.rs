//! The NVENC probe (E-19/c13, AC-28, v1.1): with `nvenc = on` the runner proves the GPU encoder
//! once at start by one real test encode with the options its jobs use, and `hello` reports the
//! result. With `nvenc = off` (the default) no test encode runs and `hello` reports no GPU.
//!
//! The test encode runs under the same process guard as a job's children (cleared environment,
//! own process group, rlimits, a wall limit that SIGKILLs the group). A child stuck in the GPU
//! driver in uninterruptible sleep does not die from SIGKILL, and the guard's reap would wait for
//! it for good; the self-abort watchdog is not running yet (and its 20 s default is shorter than
//! the probe's worst case). So the probe has its own deadline: when the probe has not ended after
//! [`PROBE_DEADLINE`], a thread logs it and ends the runner with [`EXIT_PROBE_HUNG`]. A container
//! that exits is restarted; one that never binds its socket would not be. Its stdout and stderr
//! files go to a directory next to the socket, the one place the runner writes before any job
//! exists; the directory is removed before the socket is bound.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use sc_observability::{log_error, log_info, log_warn};

use crate::config::RunnerConfig;
use crate::containment::{Sweep, kill_all_descendants};
use crate::exec::Work;
use crate::job::JobContext;
use crate::limits::JobLimits;
use crate::params::{self, VideoParams};
use crate::process::{self, Finished, Outcome, Spec};
use crate::video_args::nvenc_probe_args;

/// CUDA start-up plus a 256x256 encode of 0.1 s takes about a second; a driver that takes longer
/// than this is not used.
const PROBE_WALL: Duration = Duration::from_secs(20);
/// The null muxer writes nothing; the cap only bounds a misbehaving tool.
const PROBE_OUTPUT_BYTES: u64 = 1 << 20;
const PROBE_DIR: &str = ".nvenc-probe";
/// The probe's wall limit, the guard's wait for a killed group to end (2 s) and a margin.
pub const PROBE_DEADLINE: Duration = Duration::from_secs(30);
/// The exit code of a runner whose start-up probe did not end (1 to 3 are `main.rs`'s).
pub const EXIT_PROBE_HUNG: i32 = 4;

/// What `hello` says about the GPU encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvencStatus {
    pub probe_ok: bool,
    /// The NVENC sessions this runner proved and may hold at once: the test encode opened one,
    /// and the runner runs one job at a time, so it never holds more than that one (decision D1
    /// of the AZ-3862 spike record; the GPU's own limit is not probed).
    pub sessions: u32,
}

impl NvencStatus {
    pub const OFF: Self = Self {
        probe_ok: false,
        sessions: 0,
    };
    const PROVEN: Self = Self {
        probe_ok: true,
        sessions: 1,
    };

    /// A test encode proves the encoder only by a clean exit 0 with nothing left behind.
    fn of(finished: &Finished) -> Self {
        if finished.outcome == Outcome::Exited(0) && !finished.stragglers {
            Self::PROVEN
        } else {
            Self::OFF
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("ffmpeg ended {outcome:?}, stragglers {stragglers}, stderr tail: {stderr_tail}")]
struct ProbeFailed {
    outcome: Outcome,
    stragglers: bool,
    stderr_tail: String,
}

/// The start-up probe: `OFF` without running anything when `nvenc = off`, else one test encode by
/// `ffmpeg` with the NVENC flags of each `params_version` the decoder has a table for, each under
/// its own deadline; the encoder is proven only when every one passes (a job may name any of them).
/// Every failure (no encoder in this ffmpeg, no GPU, a driver error, a timeout) is a logged `OFF`:
/// a missing GPU never stops the runner and never fails a job.
pub fn probe(ffmpeg: &Path, config: &RunnerConfig) -> NvencStatus {
    if !config.nvenc {
        return NvencStatus::OFF;
    }
    let mut status = NvencStatus::OFF;
    for (_, params) in params::all() {
        let deadline = match Deadline::arm(PROBE_DEADLINE, end_hung_runner) {
            Ok(deadline) => deadline,
            Err(error) => {
                log_warn!(
                    "nvenc probe deadline could not start: the GPU encoder is not used",
                    err = &error
                );
                return NvencStatus::OFF;
            }
        };
        status = probe_once(ffmpeg, &params.video, config);
        deadline.disarm();
        if !status.probe_ok {
            return NvencStatus::OFF;
        }
    }
    status
}

/// The expiry of the probe's deadline: the test encode is stuck where no signal reaches it.
fn end_hung_runner() {
    log_error!(
        "nvenc probe did not end within its deadline (a GPU driver call that does not return): the runner exits"
    );
    if let Err(error) = io::stdout().flush() {
        eprintln!("cannot flush the log before exiting: {error}");
    }
    std::process::exit(EXIT_PROBE_HUNG);
}

fn probe_once(ffmpeg: &Path, video: &VideoParams, config: &RunnerConfig) -> NvencStatus {
    match run_test_encode(ffmpeg, video, config) {
        Ok(finished) => {
            let status = NvencStatus::of(&finished);
            if status.probe_ok {
                log_info!("nvenc probe passed: one encoder session proven");
            } else {
                log_warn!(
                    "nvenc probe failed: the GPU encoder is not used",
                    err = &ProbeFailed {
                        outcome: finished.outcome,
                        stragglers: finished.stragglers,
                        stderr_tail: finished.stderr_tail,
                    }
                );
            }
            status
        }
        Err(error) => {
            log_warn!(
                "nvenc probe could not run: the GPU encoder is not used",
                err = &error
            );
            NvencStatus::OFF
        }
    }
}

/// A timer thread that runs `on_expiry` unless it is disarmed within `limit`.
struct Deadline {
    disarm: Sender<()>,
    thread: JoinHandle<()>,
}

impl Deadline {
    fn arm(limit: Duration, on_expiry: impl FnOnce() + Send + 'static) -> io::Result<Self> {
        let (disarm, armed) = mpsc::channel::<()>();
        let thread = thread::Builder::new()
            .name("nvenc-probe-deadline".into())
            .spawn(move || {
                // A dropped sender (disarm) ends the wait at once; only the timeout expires.
                if armed.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                    on_expiry();
                }
            })?;
        Ok(Self { disarm, thread })
    }

    fn disarm(self) {
        drop(self.disarm);
        if self.thread.join().is_err() {
            log_error!("the nvenc probe deadline thread panicked");
        }
    }
}

fn run_test_encode(
    ffmpeg: &Path,
    video: &VideoParams,
    config: &RunnerConfig,
) -> io::Result<Finished> {
    let socket_dir = config
        .socket_path
        .parent()
        .ok_or_else(|| io::Error::other("the socket path has no directory"))?;
    let work = Work::create_at(socket_dir.join(PROBE_DIR))?;
    let input = File::open("/dev/null")?;
    // The guard's job seam; the test encode reports no progress and is never cancelled.
    let (messages, _receiver) = mpsc::channel();
    let context = JobContext::new(
        input.try_clone()?,
        Arc::new(AtomicBool::new(false)),
        messages,
        Arc::new(AtomicBool::new(false)),
    );
    let limits = JobLimits {
        cpu: 1,
        memory_bytes: config.ceilings.video.memory_bytes,
        wall: PROBE_WALL,
        stall_timeout: PROBE_WALL,
        max_output_bytes: PROBE_OUTPUT_BYTES,
    };
    let spec = Spec {
        program: ffmpeg,
        args: nvenc_probe_args(video),
        env: Vec::new(),
        cwd: work.path(),
        work: work.path(),
        input: &input,
        limits: &limits,
        memory_poll: config.memory_poll_interval,
        // One second of a test pattern, before any job: no input of a client can grow it.
        room: None,
        progress: false,
    };
    let mut finished = process::run(&spec, &context)?;
    // A process that left the group (a CUDA helper, say) must not live into the first job.
    if kill_all_descendants()? == Sweep::KilledLive {
        finished.stragglers = true;
    }
    Ok(finished)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::process::{Kill, Timing};

    fn finished(outcome: Outcome, stragglers: bool) -> Finished {
        let now = Instant::now();
        Finished {
            outcome,
            stdout: Vec::new(),
            stragglers,
            stderr_tail: String::new(),
            timing: Timing {
                started: now,
                last_progress: None,
                decided: now,
            },
        }
    }

    #[test]
    fn only_a_clean_exit_zero_proves_one_session() {
        // Arrange
        let passed = finished(Outcome::Exited(0), false);

        // Act
        let status = NvencStatus::of(&passed);

        // Assert
        assert_eq!(
            status,
            NvencStatus {
                probe_ok: true,
                sessions: 1
            }
        );
    }

    #[test]
    fn every_other_end_of_the_test_encode_reports_no_gpu() {
        // Arrange
        let ends = [
            finished(Outcome::Exited(8), false),
            finished(Outcome::Exited(187), false),
            finished(Outcome::Exited(0), true),
            finished(Outcome::Signaled(11), false),
            finished(Outcome::Killed(Kill::Wall), false),
            finished(Outcome::Killed(Kill::Memory), false),
        ];

        for end in ends {
            // Act
            let status = NvencStatus::of(&end);

            // Assert
            assert_eq!(status, NvencStatus::OFF, "{:?}", end.outcome);
        }
    }

    #[test]
    fn a_deadline_that_is_not_disarmed_in_time_runs_its_expiry() {
        // Arrange
        let (fired, expired) = mpsc::channel();

        // Act
        let deadline = Deadline::arm(Duration::from_millis(10), move || {
            fired.send(()).expect("the test waits for the expiry");
        })
        .expect("arm");

        // Assert
        assert_eq!(expired.recv_timeout(Duration::from_secs(10)), Ok(()));
        deadline.disarm();
    }

    #[test]
    fn a_disarmed_deadline_never_runs_its_expiry() {
        // Arrange
        let ran = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&ran);
        let deadline = Deadline::arm(Duration::from_secs(60), move || {
            seen.store(true, std::sync::atomic::Ordering::SeqCst);
        })
        .expect("arm");

        // Act
        deadline.disarm();

        // Assert
        assert!(!ran.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn the_probe_deadline_outlasts_the_probe_wall_and_the_group_end_wait() {
        // Arrange
        let group_end_wait = crate::process::GROUP_END_LIMIT;

        // Act
        let slack = PROBE_DEADLINE.saturating_sub(PROBE_WALL + group_end_wait);

        // Assert
        assert!(slack >= Duration::from_secs(5), "{slack:?}");
    }

    #[test]
    fn the_default_config_reports_no_gpu_without_a_tool() {
        // Arrange
        let config = RunnerConfig::load(&sc_config::ConfigSources::default()).expect("defaults");

        // Act
        let status = probe(Path::new("/nonexistent/ffmpeg"), &config);

        // Assert
        assert!(!config.nvenc);
        assert_eq!(status, NvencStatus::OFF);
    }
}
