//! Every integration test of this crate in one program: one link instead of 18. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

//! AZ-3855 through the real runner binary: kill-all after every job, `work/` removed on every
//! path, hostile-class outcomes end the runner after the typed reply, clean failures do not.
//! `vips` is a stub that only creates hostile behaviour; everything else is real.
mod common;
mod containment;
mod image_bounds;
mod image_fidelity;
mod image_hostile;
mod image_render;
mod nvenc_probe;
mod poster_proofs;
mod probe_bounds;
mod probe_facts;
mod release_check;
mod runner_process;
mod safe_open;
mod self_abort;
mod socket_loop;
mod video_jobs;
mod video_kills;
mod video_transcode;
mod watchdog;
