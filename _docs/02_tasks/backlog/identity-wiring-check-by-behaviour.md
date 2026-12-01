---
kind: queue-item
order: 500
source: cumulative review of batches 152-154 (C10)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# pipeline_large_upload and the identity config tests: no text wiring check, under the size cap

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
