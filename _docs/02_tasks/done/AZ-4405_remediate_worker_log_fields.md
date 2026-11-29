# Remediate: worker log lines carry job_id, kind, attempt, slot and err_code

**Task**: AZ-4405_remediate_worker_log_fields
**Name**: Worker log fields
**Description**: Give every log line the worker supervisor writes while a slot serves a job the fields 09 §8 names (`job_id`, `kind`, `attempt`, `slot`, and `err_code` on failures), through the `job_span` of `sc_observability` that the decoder already uses
**Complexity**: 2 points
**Dependencies**: AZ-4402_remediate_decoder_log_job_id (done: `sc_observability::job_span`), AZ-3878 (worker suite, done)
**Component**: 09 worker supervisor (with helper `sc_observability`)
**Tracker**: AZ-4405
**Epic**: AZ-3639 (E-20)
**Ref**: cumulative review of batches 143-145, finding 2 (settled by `_docs/02_document/components/09_worker_supervisor/description.md:114`)

## Dependencies

### Document Dependencies
- `_docs/02_document/components/09_worker_supervisor/description.md` §8 — "JSON, `component=worker`, fields `job_id`, `kind`, `attempt`, `slot`, `err_code`; never paths or decoder stderr beyond a 2 KiB sanitised tail on WARN".
- `_docs/02_document/contracts/shared_observability/sc_observability.md` (`job_span` and the `job_id` field, version 1.4.0).

## Problem

09 §8 names five fields for the worker's log lines. None of them is written today: the slot loop logs without a span and without these fields (`src/worker/src/slot_loop/watchdog.rs:106`, `lease.rs:93`, `mod.rs:253`, `:312`). Batch 144 gave the decoder's lines the job id (`sc_observability::job_span`, AZ-4402), so an operator can follow a job through the decoder but not through the worker that leased it, and the two cannot be joined by job.

## Outcome

- While a slot serves a job (lease, fetch, decode, post, release), every worker log line carries `job_id`, `kind`, `attempt` and `slot`, through `sc_observability::job_span(job_id)` plus the three other fields, entered on the slot's task and left when the slot is free again.
- A failure line carries `err_code` (the worker's error class, never a path or decoder stderr beyond the sanitised tail).
- Lines outside a job (start-up, self-check, shutdown) carry none of the job fields.

## Scope

### Included
- The span and fields in the slot loop; `sc_observability` gains only what the worker needs that the decoder did not (for example `kind`, `attempt`, `slot` field names), with its contract updated.
- A log-field test on the worker's captured JSON output.

### Excluded
- Metrics (09 §8 metric names): unchanged.
- The decoder side (AZ-4402, done).

## Acceptance Criteria

**AC-1: Job lines carry the job fields**
Given a worker slot that leases a job and runs it to the end (success) and another that fails it (decoder error)
When the worker's JSON log lines of both are collected
Then every line written between the lease and the release carries `job_id` equal to the job's id, `kind`, `attempt` and `slot`, and the failure line also carries `err_code`

**AC-2: Nothing leaks**
Given the same run
When the lines are scanned
Then no line contains a scratch path, a blob key or decoder stderr beyond the sanitised tail, and lines outside a job carry no `job_id`

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Captured JSON lines of a slot job with the fake decoder | fields present with the job's values |
| AC-2 | Same capture | no path, no `job_id` outside a job |

## Constraints

- Field names and the JSON shape come from `sc_observability`; the worker does not format its own fields.
- Async: the span is attached to the slot's future (`Instrument`), not entered across an `await` with a guard.

## Status (batch 146, 2026-11-29)

Done: each slot job runs inside `sc_observability::slot_job_span(job_id, kind, attempt, slot)` (`src/worker/src/slot_loop/mod.rs` `run_job`, the heartbeat task inherits it); `job failed` carries `err_code`, `job finished` ends every job; every failure code is built through `Failure::new`, which asserts the log-code shape in debug builds. Test ST-09-4 `src/worker/tests/slot_loop_logs.rs`; contract `sc_observability.md` 1.5.0.
