//! Media claim performance PT-08-1 and PT-08-2 (AZ-3848) on a real PostgreSQL 18 (`DATABASE_URL`, a superuser URL),
//! through the real `JobQueue`. A test binary of its own, as the 03 and 06 perf suites are: its closed claim loops
//! load the database server, so under `cargo test` they never run beside the wall-clock bounds of the `media` suite
//! (IT-08-5's 200 ms claim); under nextest that case runs alone (`.config/nextest.toml`).
//!
//! Each scenario has a functional case that runs on any host and asserts only what does not depend on the hardware,
//! printing its times as `NOT-RUN(HW-REF)`, and the full scenario with its timing thresholds, ignored by default and
//! valid on REF-SRV only (`environment.md`, C-REF). The fixtures are the `media` suite's, included by path.

#[allow(dead_code, unused_imports)]
#[path = "../media/plans_support.rs"]
mod plans_support;
#[allow(dead_code, unused_imports)]
#[path = "../media/queue_support.rs"]
mod queue_support;
#[allow(dead_code, unused_imports)]
#[path = "../media/support.rs"]
mod support;

mod perf_claims;
mod perf_priority;
mod perf_support;
