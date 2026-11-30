---
kind: queue-item
order: 500
source: found in batch 151 (AZ-4023 worker, review F5 follow-up)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# The identity providers check names a missing CA instead of aborting `doctor`

## Problem
01's `IdentityProvidersCheck::new` builds a platform verifier, and `providers_check(...)?` in
`src/server/src/root/lists.rs` returns its error, so with no CA certificate loadable (an empty trust store or a bad
`SSL_CERT_DIR` / `SSL_CERT_FILE`) both `DoctorChecks` and `PreFlightChecks` fail to build: `doctor` and
`doctor --pre-flight` print no finding at all. AZ-4023 fixed the same pattern for its own checks (`ProbeTls` keeps the
build error and reports it as a Fail).

## Outcome
The providers check keeps the build error and reports it as a Fail naming the trust store; every other check still runs.

## Code sections
`src/components/01_identity/src/` (the providers check), `src/server/src/root/lists.rs` (`providers_check`).

## Acceptance checks
With `SSL_CERT_FILE` pointing at an empty file, `doctor` prints the other findings and one providers Fail naming the CA.

## Needs
none

## Constraints
none
