//! The janitor scheduler of `serve`: one timer loop per registered [`contracts::Janitor`], the janitor metrics
//! and the `scheduler_alive` readiness item, plus the audit retention janitor.
//!
//! The loops hold no logic: sleep until the next due moment, call `run_cycle(now)`, record the outcome. Each
//! loop keeps a fixed grid (start, plus an offset by list position below the shortest interval, plus whole
//! intervals), so janitors that share an interval never fall due together and no loop drifts; a cycle that
//! overruns is followed at once and the missed moments are skipped. No janitor waits for another. There is no
//! leader and no advisory lock; claims are the janitors' own (`SKIP LOCKED` or leases), and the scheduler opens
//! no database connection.

mod audit;
mod engine;
mod metrics;
mod readiness;

pub use audit::AuditRetentionJanitor;
pub use engine::{Scheduled, Scheduler, SchedulerError};
pub use metrics::JanitorMetrics;
pub use readiness::SchedulerAlive;
