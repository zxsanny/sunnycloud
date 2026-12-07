---
kind: queue-item
order: 500
source: found in batch 145 (D10 decoder worker)
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: D20 (owner 2026-12-02: no infra or integration-layer test work; parked, not deleted)
created: 2026-11-29
scanned: 2026-12-07
---
# The decoder suite script always rebuilds the test image from the working tree

## Problem
`scripts/ci/decoder-suite.sh:81-83` always runs `docker build --target test-stubs`, and that stage copies `src/`
(`deploy/docker/decoder.Dockerfile:90,97`). Any edit under `src/`, even a test file, triggers a Rust rebuild, and the
image is retagged from the shared working tree, including other workers' uncommitted changes. A worker that only changes
container tests cannot run the suite on the images of the last commit without bypassing the script.

## Outcome
A switch (for example `DECODER_SUITE_REUSE_IMAGES=1`) runs the suite against existing `DECODER_IMAGE` and
`DECODER_TEST_IMAGE` tags without building, and refuses when either tag is missing; the default (build) stays as CI uses it.

## Code sections
`scripts/ci/decoder-suite.sh`, its header and `scripts/ci/README.md`.

## Acceptance checks
With the switch, no `docker build` runs and a missing tag fails with a clear message; without it, CI behaves as today.

## Needs
none

## Constraints
CI keeps building the images it tests.
