//! The handler of the real runner: the executors behind the socket. Each job gets its own
//! `work/`, removed on every way out of the job.

use std::path::{Path, PathBuf};
use std::time::Instant;

use media_shared::decoder_protocol::{Capabilities, DecodeError, Response, SelfCheckReport};

use sc_observability::log_error;

use crate::build_facts::{BUILD_FACTS_PATH, BuildFacts};
use crate::config::RunnerConfig;
use crate::containment::{Sweep, kill_all_descendants};
use crate::exec::{Exec, ExecutorConfig, Work, internal};
use crate::failure::Failure;
use crate::image;
use crate::job::{Job, JobContext, JobHandler, JobSpec};
use crate::leftovers::remove_leftovers;
use crate::memory_room::MemoryRoom;
use crate::nvenc::NvencStatus;
use crate::params;
use crate::tools::Tools;
use crate::video;

pub struct MediaHandler {
    tools: Tools,
    config: ExecutorConfig,
    facts: BuildFacts,
    nvenc: NvencStatus,
    room: Option<MemoryRoom>,
    scratch_root: PathBuf,
}

impl MediaHandler {
    /// `nvenc` is the result of the start-up probe ([`crate::nvenc::probe`]), cached for the
    /// life of the runner.
    pub fn new(tools: Tools, config: &RunnerConfig, nvenc: NvencStatus) -> Self {
        Self {
            tools,
            config: ExecutorConfig {
                photo_max_pixels: config.photo_max_pixels,
                memory_poll: config.memory_poll_interval,
                nvenc_ready: nvenc.probe_ok,
            },
            facts: BuildFacts::load(Path::new(BUILD_FACTS_PATH)),
            nvenc,
            room: MemoryRoom::of_this_container(),
            scratch_root: config.scratch_root.clone(),
        }
    }

    fn execute(
        &self,
        job: &Job,
        context: &JobContext,
        job_dir: &Path,
        work: &Work,
    ) -> Result<Response, Failure> {
        let exec = Exec {
            tools: &self.tools,
            config: &self.config,
            limits: &job.limits,
            started: Instant::now(),
            context,
            job_dir,
            work,
            room: self.room.as_ref(),
        };
        match &job.spec {
            JobSpec::Probe { .. } => image::probe(&exec),
            JobSpec::RenderStill {
                max_edge,
                poster_at_ms,
                params_version,
                ..
            } => {
                let params = params::for_version(*params_version)?;
                image::render_still(&exec, params, *max_edge, poster_at_ms.unwrap_or(0))
            }
            JobSpec::Transcode { plan, .. } => video::transcode(&exec, *plan),
        }
    }
}

impl JobHandler for MediaHandler {
    fn capabilities(&self) -> Capabilities {
        self.facts.capabilities(crate::PROTOCOL_VERSION, self.nvenc)
    }

    fn self_check(&self, forbidden_targets: &[String]) -> SelfCheckReport {
        crate::self_check::report(forbidden_targets)
    }

    /// Runs the job, then kills and reaps every descendant of the runner, removes `work/` and
    /// other leftovers, and only then returns the response (10 section 3, containment). The order holds on every
    /// way out of the job: success, a typed failure, a guard kill and a cancel.
    fn run(&self, job: &Job, context: &JobContext) -> Response {
        let job_dir = Path::new(job.spec.job_dir());
        let work = Work::create(job_dir).map_err(|error| internal("cannot make work/", &error));
        let result = match &work {
            Ok(work) => self.execute(job, context, job_dir, work),
            Err(failure) => Err(*failure),
        };
        let sweep = kill_all_descendants();
        drop(work);
        // Only with every descendant gone. After a failed kill the runner ends and the next start does it.
        if sweep.is_ok() {
            remove_leftovers(&self.scratch_root);
        }
        let mut hostile = result
            .as_ref()
            .err()
            .is_some_and(|failure| failure.is_hostile());
        let mut response = result.unwrap_or_else(Failure::response);
        match sweep {
            Ok(Sweep::Clean) => {}
            Ok(Sweep::KilledLive) => {
                log_error!(
                    "a descendant of the runner was alive at the end of a job and was killed"
                );
                hostile = true;
                response = Response::Error(DecodeError::OutputInvalid);
            }
            Err(error) => {
                log_error!(
                    "descendants of the runner could not be killed",
                    err = &error
                );
                hostile = true;
                response = Response::Error(DecodeError::OutputInvalid);
            }
        }
        if hostile {
            context.mark_hostile();
        }
        response
    }
}
