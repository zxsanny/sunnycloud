# pipeline_large_upload and the identity config tests: no text wiring check, under the size cap

**Task**: AZ-4438_identity_wiring_check_by_behaviour
**Name**: pipeline_large_upload and the identity config tests: no text wiring check, under the size cap
**Description**: pipeline_large_upload and the identity config tests: no text wiring check, under the size cap
**Complexity**: 2 points
**Dependencies**: AZ-4432, AZ-4417
**Component**: 01 identity and server tests
**Tracker**: AZ-4438
**Epic**: AZ-3623
**Ref**: backlog `identity-wiring-check-by-behaviour`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `identity-wiring-check-by-behaviour`

## Problem
src/server/tests/pipeline_large_upload.rs (498 lines) matches exact source strings (`guard: accounts,`, `services.get::<IdentityAccounts>().await?`); it broke in batch 152 and was edited by hand again. 01_identity/tests/config.rs is 494 lines.

## Outcome
The wiring check becomes a behaviour check (the request path refuses without the service); both files split by responsibility.

## Code sections
src/server/tests/pipeline_large_upload.rs, src/components/01_identity/tests/config.rs

## Acceptance checks
Renaming a binding in root/domain.rs does not break the test; both files under 450 lines.

## Needs
none

## Constraints
none
