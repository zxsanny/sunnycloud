# Remove TreeError::EditedSince

**Task**: AZ-4425_tree_error_edited_since_removed
**Name**: Remove TreeError::EditedSince
**Description**: No path answers edited_since without current_revision
**Complexity**: 1 points
**Dependencies**: AZ-4400
**Component**: 02 tree
**Tracker**: AZ-4425
**Epic**: AZ-3640
**Ref**: backlog `tree-error-edited-since-test-only`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `tree-error-edited-since-test-only`

## Problem
`src/components/02_tree/src/error.rs:16,40,53-63` keeps `TreeError::EditedSince`, whose `into_domain` builds the
`edited_since` problem with default parameters, so without `current_revision`. Only a test constructs it
(`src/components/02_tree/tests/tree/errors.rs:23`); the real path is `TreeServiceError::EditedSince{current_revision}`
(AZ-4400). A later caller of the variant would answer a 409 that contradicts `contracts/11_http_api/problem_details.md:59`.

## Outcome
The variant is removed (with its test row), or kept with `current_revision` and mapped like the service error; check
`contracts/02_tree/tree_service.md` for a listing of the variants first.

## Code sections
`src/components/02_tree/src/error.rs`, `src/components/02_tree/tests/tree/errors.rs`, `contracts/02_tree/tree_service.md`.

## Acceptance checks
No code path can produce an `edited_since` problem without `current_revision`.

## Needs
none

## Constraints
none
