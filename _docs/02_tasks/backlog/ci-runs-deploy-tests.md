---
kind: queue-item
order: 500
source: found in batch 146 (AZ-4021 worker)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# CI runs the deploy checks (`deploy/tests/*.sh`), the release Caddyfile check first

## Problem
`deploy/tests/check-caddyfile.sh` (AZ-4021: `caddy validate` and `caddy adapt` in the pinned image, about 30 properties
of the adapted JSON, the 16 §5 CSP string) runs only by hand and in the agent's local pre-push list
(`_docs/04_deploy/ci_cd_pipeline.md`). No job of `.github/workflows/ci.yml` runs `deploy/tests/*.sh`, so a change to the
release Caddyfile can reach `main` unchecked.

## Outcome
A CI step (the `images` or `supply-chain` job, whichever already has Docker) runs `deploy/tests/check-caddyfile.sh` and
the other `deploy/tests` checks that need no built image.

## Code sections
`.github/workflows/ci.yml`, `deploy/tests/`, `scripts/ci/README.md`.

## Acceptance checks
A seeded bad Caddyfile (`CADDYFILE=<copy>`) fails the CI step; the real one passes.

## Needs
none

## Constraints
none
