//! What one job needs to start children: the tools, the limits, the directories and the job's
//! `work/`, which is removed on every way out of the job.

use std::fs;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{DecodeError, LimitKind};
use sc_observability::{log_error, log_warn};

use crate::failure::{Failure, check};
use crate::job::JobContext;
use crate::limits::JobLimits;
use crate::process::{self, Finished, Spec};
use crate::tools::Tools;

const WORK: &str = "work";
const OUT: &str = "out";

/// `job_dir/work`, empty at creation and removed on drop.
pub(crate) struct Work {
    path: PathBuf,
}

impl Work {
    pub(crate) fn create(job_dir: &Path) -> io::Result<Self> {
        Self::create_at(job_dir.join(WORK))
    }

    /// An empty directory at `path`, removed on drop (the start-up test encode uses one too).
    pub(crate) fn create_at(path: PathBuf) -> io::Result<Self> {
        // Left behind by an earlier job that the runner did not outlive; `remove_dir_all` does
        // not follow a symlink, it removes the link.
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(&path)?,
            Ok(_) => fs::remove_file(&path)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::create_dir(&path)?;
        Ok(Self { path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.path) {
            log_error!("cannot remove work/ after a job", err = &error);
        }
    }
}

/// The settings of the executors that come from the runner's config rather than from the job.
#[derive(Debug, Clone, Copy)]
pub struct ExecutorConfig {
    pub photo_max_pixels: u64,
    pub memory_poll: Duration,
    /// The start-up test encode of the GPU encoder passed: a `Plan` for `Nvenc` may run.
    pub nvenc_ready: bool,
}

pub(crate) struct Exec<'a> {
    pub tools: &'a Tools,
    pub config: &'a ExecutorConfig,
    pub limits: &'a JobLimits,
    /// When the job started: `limits.wall` bounds the whole job, so each child gets only the
    /// time that is left (a photo runs `vipsheader` twice and then `vips thumbnail`).
    pub started: Instant,
    pub context: &'a JobContext,
    pub job_dir: &'a Path,
    pub work: &'a Work,
}

impl Exec<'_> {
    pub(crate) fn out_dir(&self) -> PathBuf {
        self.job_dir.join(OUT)
    }

    /// `out/` as a real directory: a symlink there would send the output elsewhere.
    pub(crate) fn checked_out_dir(&self) -> Result<PathBuf, Failure> {
        let out = self.out_dir();
        match fs::symlink_metadata(&out) {
            Ok(meta) if meta.is_dir() => Ok(out),
            Ok(_) => Err(DecodeError::Corrupt.into()),
            Err(error) => Err(internal("cannot inspect out/", &error)),
        }
    }

    /// The job's limits for the next child: the wall is what is left of the job's wall. A job
    /// whose wall is spent starts no further child and ends as a wall kill would, with one log
    /// line (no child ran, so `check` logs nothing for it).
    pub(crate) fn child_limits(&self) -> Result<JobLimits, Failure> {
        let elapsed = self.started.elapsed();
        remaining(self.limits, elapsed).ok_or_else(|| {
            log_warn!(
                "media tool not started: the job's wall is spent",
                duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            );
            Failure::limit(LimitKind::Wall)
        })
    }

    /// Runs one child with `input` as its `/proc/self/fd/9` and returns it when it ended with
    /// exit code 0; any other end is the typed failure.
    pub(crate) fn run(
        &self,
        tool: &'static str,
        program: &Path,
        args: Vec<String>,
        env: Vec<(&'static str, String)>,
        cwd: &Path,
        input: &File,
    ) -> Result<Finished, Failure> {
        let limits = self.child_limits()?;
        let spec = Spec {
            program,
            args,
            env,
            cwd,
            work: self.work.path(),
            input,
            limits: &limits,
            memory_poll: self.config.memory_poll,
            progress: false,
        };
        let finished = process::run(&spec, self.context)
            .map_err(|error| internal("cannot run a media tool", &error))?;
        check(tool, &finished)?;
        Ok(finished)
    }
}

/// `limits` with the wall cut to what `elapsed` leaves of it, or `None` when nothing is left.
fn remaining(limits: &JobLimits, elapsed: Duration) -> Option<JobLimits> {
    let wall = limits
        .wall
        .checked_sub(elapsed)
        .filter(|rest| !rest.is_zero())?;
    Some(JobLimits { wall, ..*limits })
}

#[derive(Debug, thiserror::Error)]
#[error("{what}: {cause}")]
struct Fault {
    what: &'static str,
    cause: String,
}

/// A fault of the runner's own environment (a tool that will not start, a directory that
/// cannot be made) is not the file's fault; it is logged in full and answered as an invalid
/// output, the only typed answer that does not blame the input.
pub(crate) fn internal(what: &'static str, source: &io::Error) -> Failure {
    log_error!(
        "job failed inside the runner",
        err = &Fault {
            what,
            cause: source.to_string(),
        }
    );
    DecodeError::OutputInvalid.into()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::remaining;
    use crate::limits::JobLimits;

    fn limits(wall_ms: u64) -> JobLimits {
        JobLimits {
            cpu: 2,
            memory_bytes: 1 << 30,
            wall: Duration::from_millis(wall_ms),
            stall_timeout: Duration::from_secs(60),
            max_output_bytes: 1 << 20,
        }
    }

    #[test]
    fn the_next_child_gets_only_the_wall_the_job_has_left() {
        // Arrange
        let job = limits(120_000);

        // Act
        let child = remaining(&job, Duration::from_millis(45_500)).expect("time is left");

        // Assert
        assert_eq!(
            child,
            JobLimits {
                wall: Duration::from_millis(74_500),
                ..job
            }
        );
    }

    #[test]
    fn a_job_whose_wall_is_spent_starts_no_further_child() {
        // Arrange
        let job = limits(120_000);

        // Act
        let at_the_limit = remaining(&job, Duration::from_millis(120_000));
        let past_it = remaining(&job, Duration::from_millis(218_000));

        // Assert
        assert_eq!((at_the_limit, past_it), (None, None));
    }
}
