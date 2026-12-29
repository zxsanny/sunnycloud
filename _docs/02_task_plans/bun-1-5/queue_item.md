---
kind: queue-item
order: 570
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: claimed
loop: 60
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# Bun 1.5.0 everywhere

## Problem
The web app, the Word engine in the server image and the browser tests use Bun 1.4.5. PR 20 changes one image and fails in two test jobs.

## Outcome
Bun 1.5.0 (2026-12-18) is used in every place, or its refusal is written down with the reason.

## Code sections
`deploy/docker/api.Dockerfile` (3 stages), `tests/mocks/idp/`, `src/web/` (`package.json`, `ci/web-ci.sh`, `tests/e2e/Dockerfile`, `README.md`), `src/word/package.json`, `tests/e2e/package.json`, `scripts/ci/install-tools.sh`, `CONTRIBUTING.md`, the lock files.

## Acceptance checks
1. No 1.4.5 is left in code, CI or scripts.
2. Web lint, types, unit and browser tests, the Word engine's tests and the full Rust run pass; CI green, image builds included.
3. The workarounds written for 1.4.5 are tried without: gone if no longer needed.

## Needs
none

## Constraints
Bun stays the only package manager. Before taking it, look at the publishing date of every package the lock file changes.
