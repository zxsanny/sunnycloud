//! The `decoder-runner` process (component 10): the Unix socket server of decoder protocol v1.
//!
//! One connection and one job at a time. The framing, the strict parser and the session rules
//! come from `media_shared::decoder_protocol`; this crate adds the runner side:
//!
//! - `hello`, `self_check` and `cancel` are answered by the loop; `probe`, `render_still` and
//!   `transcode` go to a [`JobHandler`] on a job thread (the executors, E-19/c08 to c11).
//! - `Alive` goes out every `decoder_alive_interval` while a job runs and never while idle;
//!   each [`JobContext::progress`] call is one `Progress` event.
//! - `cancel` sets the job's cancel flag; the job's own response is replaced by `Cancelled`.
//!   Connection loss sets the same flag and sends nothing.
//! - A `cancel` on an idle session is a no-op and gets no reply (the session rule: it lost a
//!   race with the job's response).
//! - Every requested limit is clamped to the runner's ceilings ([`JobLimits::clamp`]) before
//!   the handler sees it. A `probe` carries no limits and runs under the photo ceilings.
//! - Before the handler sees a job, `job_dir` is resolved inside `decoder_scratch_root` with no
//!   symlink and `in/source` is opened as a regular single-link file ([`safe_open`]); anything
//!   else is answered `Corrupt` and no handler runs.
//! - The loop bumps a [`Heartbeat`] on every pass and a [`Watchdog`] thread aborts the process
//!   when it stops moving for `decoder_watchdog`. With the `test-freeze` feature (test images
//!   only) `SIGUSR1` freezes the loop so that this can be shown.
//! - A client violation is answered `ProtocolViolation` and [`serve`] returns
//!   [`Exit::ProtocolViolation`]; the binary then exits with code 2.
//! - With `nvenc = on` one real test encode of `h264_nvenc` runs at start ([`nvenc::probe`]);
//!   `hello` reports its cached result, and a `Plan` for `Nvenc` runs only after it passed.
//! - After every job the handler kills every descendant of the runner (it is a subreaper) and
//!   removes `work/` before the response goes out. A hostile-class job outcome (a crash, a limit
//!   exceeded, a descendant found alive) is answered and then ends the runner: [`Exit::HostileOutcome`],
//!   exit code 3.
//! - At start and after every job the runner removes what its user left on the scratch mount: the supervisor,
//!   another user, cannot ([`remove_leftovers`]).
//! - A media child is also stopped when the container's memory limit is nearly reached, so that the
//!   kernel's OOM killer does not have to act: it can pick the runner.

mod build_facts;
pub mod config;
mod connection;
mod containment;
pub mod error;
mod exec;
mod failure;
mod ffprobe;
pub mod handler;
pub mod health;
mod image;
pub mod job;
mod leftovers;
pub mod limits;
mod memory_room;
pub mod nvenc;
mod params;
mod poster;
pub mod proc_table;
mod process;
mod progress;
pub mod safe_open;
mod self_check;
pub mod server;
pub mod sniff;
pub mod socket;
mod sys;
#[cfg(feature = "test-freeze")]
pub mod test_freeze;
pub mod tools;
mod video;
mod video_args;
pub mod watchdog;

pub use config::RunnerConfig;
pub use connection::TICK;
pub use containment::become_subreaper;
pub use error::RunnerError;
pub use handler::MediaHandler;
pub use job::{Job, JobContext, JobHandler, JobSpec};
pub use leftovers::remove_leftovers;
pub use limits::{Ceilings, JobLimits, LimitClass};
pub use server::{Exit, serve};
pub use tools::Tools;
pub use watchdog::{Heartbeat, Watchdog, disable_dumps};

/// The only protocol version this runner speaks.
pub const PROTOCOL_VERSION: u32 = 2;
