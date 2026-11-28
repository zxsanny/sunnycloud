# Code Review Report

**Batch**: 144, AZ-4402 (decoder log lines carry the job id) | **Date**: 2026-11-28 | **Verdict**: PASS_WITH_WARNINGS (one Low, accepted)

Parent review of the diff (14 files: `sc_observability` field and span, the runner's connection, ST-10-4, docs).

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Low | Spec-Gap | `src/decoder/src/connection.rs` (`start`, `RunningJob.span`) | A `Busy` refusal written while a job runs carries the running job's id, although it answers another request. | Accepted: AZ-4402 AC-1 defines the span as every line between the request and the reply; the refusal names no other job. |

## Checked and fine

- The job id is the one the supervisor sent: a request carries `job_dir`, which 09 names `<scratch root>/<job id>` from the job's UUID (`src/worker/src/scratch/mod.rs:127-128`); a non-UUID name (a test's directory) gives no `job_id`.
- The span covers the job thread and the connection thread from the request until the reply, or until the join when no reply goes out; the refusal and spawn-failure paths drop it at the end of `start`; one job at a time, so spans never nest.
- `sc_observability` accepts `job_id` only as a UUID, like its other ids; no existing field or line shape changes; other crates never set it; the re-exports follow the existing `pub use tracing::Level`, so the decoder gains no dependency and `Cargo.lock` is unchanged.
- The renamed ST-10-4 case fails on the batch 143 images and passes on the batch 144 images; the tail, ASCII and path bounds hold.
