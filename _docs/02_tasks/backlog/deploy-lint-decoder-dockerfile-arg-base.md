---
kind: queue-item
order: 500
source: found in batch 147 (AZ-3935 worker)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# `deploy/tests/lint.sh` fails on the decoder Dockerfile's `FROM ${TEST_STUBS_BASE}`

## Problem
`deploy/tests/lint.sh:12-21` requires every `FROM` to be a pinned digest; `deploy/docker/decoder.Dockerfile` has
`FROM ${TEST_STUBS_BASE}` (the test-stubs stage, its base passed by `scripts/ci/decoder-suite.sh`), so the lint fails on
the tree as it is (pre-existing, found while checking `api.Dockerfile`).

## Outcome
The lint accepts a build-argument base whose default (or every caller) is a pinned image, or the stage is restructured;
the lint passes on the tree.

## Code sections
`deploy/tests/lint.sh`, `deploy/docker/decoder.Dockerfile`, `scripts/ci/decoder-suite.sh`.

## Acceptance checks
`deploy/tests/lint.sh` passes; an unpinned `FROM image:tag` still fails it.

## Needs
none

## Constraints
none
