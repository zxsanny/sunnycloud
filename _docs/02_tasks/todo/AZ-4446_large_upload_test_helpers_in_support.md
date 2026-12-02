# The large-upload test helpers live in `pipeline_support`

**Task**: AZ-4446_large_upload_test_helpers_in_support
**Name**: The large-upload test helpers live in `pipeline_support`
**Description**: The large-upload test helpers live in `pipeline_support`
**Complexity**: 1 points
**Dependencies**: AZ-4438
**Component**: server tests
**Tracker**: AZ-4446
**Epic**: AZ-3647
**Ref**: backlog `large-upload-test-helpers-in-support`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `large-upload-test-helpers-in-support`

## Problem
`all_blocks` (three identical bodies), `LANES` (four copies) and `MIB` (three copies) were copied into the four
`pipeline_large_upload*.rs` files and `pipeline_support/scrub.rs`.

## Outcome
`LargeFile::all_blocks()` and one `LANES` in `pipeline_support/large.rs`; the copies removed.

## Code sections
`src/server/tests/pipeline_large_upload*.rs`, `src/server/tests/pipeline_support/{large,scrub}.rs`.

## Acceptance checks
The four large-upload test targets pass unchanged; no copy of the helpers is left.

## Needs
none

## Constraints
none
