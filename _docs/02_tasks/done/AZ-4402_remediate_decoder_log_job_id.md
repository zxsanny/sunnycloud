# Remediate: decoder log lines carry the job id

**Task**: AZ-4402_remediate_decoder_log_job_id
**Name**: Decoder log job id
**Description**: Give every log line the decoder runner writes while it serves a job the job's id, through a `job_id` field and a job span in `sc_observability`, as 10 §8 and ST-10-4 require
**Complexity**: 2 points
**Dependencies**: AZ-3852_decoder_protocol_module, AZ-3853_decoder_runner_socket_loop (both done); AZ-3866 closes after this task (its ST-10-4 case proves it)
**Component**: 10 decoder (with helper `sc_observability`)
**Tracker**: AZ-4402
**Epic**: AZ-3634 (E-19)
**Ref**: remediation of AZ-3866 AC-7 (gap G-10-10, batch 143; settled by `_docs/02_document/components/10_decoder/description.md:99`)

## Problem

10 §8 (`components/10_decoder/description.md:99`) and ST-10-4 (`components/10_decoder/tests.md`) say the runner's log lines name the job they belong to. The shared field set (`src/shared/observability/src/logging/field.rs:12-40`) has no `job_id`, so the lines carry none; the case `known_failure_st_10_4_*` (`src/decoder/tests/container/st_logs.rs`) is out of the gate.

## Outcome

- `sc_observability` has a `job_id` field and a `job_span` (as `account_span`, `src/shared/observability/src/logging/mod.rs:207`); the runner enters it on its job thread (`src/decoder/src/connection.rs:210`), so every line written while a job runs carries it.
- The ST-10-4 case loses its `known_failure_` prefix and gates.

## Acceptance Criteria

**AC-1: Every job line names the job**
Given a job that fails with a tool error and one that succeeds
When the runner's log is read
Then every line written between the request and the reply carries the job's id, and no other line does

**AC-2: Nothing else leaks**
Given ST-10-4's hostile stderr
When the log is read
Then the existing bounds hold (tail cap, printable ASCII, no scratch path)

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | `job_span` adds `job_id` to an event inside it | field present inside, absent outside |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2 | H3, the release image | ST-10-4 | job id on every job line; bounds hold | ST-10-4 |

## Constraints

- No other component's log shape changes; the field is optional for every other user of `sc_observability`.
