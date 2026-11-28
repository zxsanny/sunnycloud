# Remediate: the decoder's wall answer reaches the supervisor before its watchdog

**Task**: AZ-4401_remediate_supervisor_wall_margin
**Name**: Supervisor wall margin
**Description**: Let the decoder's own `LimitExceeded{wall}` reach the supervisor and count as permanent, by giving the supervisor's tier-2 wall watchdog a margin over the job timeout it sends, so a hostile photo or video ends after one full timeout instead of three attempts and three slot outages
**Complexity**: 2 points
**Dependencies**: AZ-3878_worker_integration_suite (done)
**Component**: 09 worker_supervisor
**Tracker**: AZ-4401
**Epic**: AZ-3639 (E-20)
**Ref**: remediation found by the cumulative review of batches 140-142 (`_docs/03_implementation/cumulative_review_batches_140-142_loop1_report.md`, finding 1)

## Problem

The supervisor sends `limits.wall` = `photo_job_timeout` or `video_job_timeout` (`src/worker/src/slot_loop/config.rs:18-21`, `:50`, `:60`) and its own wall watchdog uses the same duration, started before the request is written (`src/worker/src/slot_loop/watchdog.rs:84-93`). It therefore always trips first: it cancels the call, waits `decoder_cancel_grace` and drops whatever the decoder answers, then returns `Unhealthy(WallLimit)` (`watchdog.rs:98-103`), which retries the job and takes the slot out of service (`src/worker/src/slot_loop/failure.rs:155`). The decoder's `LimitExceeded{wall}`, which 09 §3 step 5 lists among the permanent codes (`_docs/02_document/components/09_worker_supervisor/description.md:73`), never reaches the supervisor. Since batch 142 the decoder's wall bounds the whole request (`src/decoder/src/exec.rs`, `components/10_decoder/description.md` §2), so the decoder does answer within the timeout.

## Outcome

- A request whose decoder work runs out of wall ends with the decoder's `LimitExceeded{wall}`, recorded as permanent; no retry and no slot outage for it.
- The supervisor's watchdog remains the backstop for a decoder that does not answer at all (frozen, hung socket): it still trips, a bounded margin after the job timeout.

## Scope

### Included
- The wall watchdog of `slot_loop/watchdog.rs` gets a margin over the sent `limits.wall` (for example `decoder_cancel_grace`, or a fixed bound stated in 09 §3), and its doc and the 09 description say which wins when.
- 09 component tests: a decoder (FD, the scripted fake decoder of the worker suite, or a unit double of the call) that answers `LimitExceeded{wall}` at the wall is recorded permanent; one that never answers is still cut at wall + margin.

### Excluded
- The decoder's limits (batch 142); the silence watchdog; any config key rename.

## Acceptance Criteria

**AC-1: The decoder's wall answer wins**
Given a decoder call that answers `LimitExceeded{wall}` just after `limits.wall`
When the supervisor waits for it
Then the answer is taken, the job fails permanent with the limit, the slot stays in service and the job is not retried

**AC-2: A silent decoder is still cut**
Given a decoder call that never answers and keeps sending `Alive`
When `limits.wall` plus the margin passes
Then the watchdog trips as today (cancel, grace, `Unhealthy(WallLimit)`)

**AC-3: The rule is written**
Given 09 description §3
When the wall watchdog is described
Then it states the margin and that the decoder's own wall answer is the normal end

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | watchdog with a call answering at wall + a few ms | answer returned, no trip |
| AC-2 | watchdog with a call that never answers | trip at wall + margin |

## Constraints

- Real decoder or the suite's FD in the component tests; no change to the decoder protocol.
- A design decision if 09 does not settle the margin: run `autodev/protocols/design-decisions.md` before choosing it.
