---
kind: queue-item
order: 500
source: found in batch 146 (AZ-4021 worker)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# The web app's CSP string has one source

## Problem
The 16 §5 policy string is written in five places: `deploy/compose/Caddyfile`, `deploy/compose/Caddyfile.mvp`,
`tests/e2e/server/web-server.ts:11`, `deploy/tests/check-caddyfile.sh`, `tests/consumer/suites/edge/edgekit.py`. A change
(for example `object-src 'none'` for the v1.2 vault page) must find all five.

## Outcome
The checks read the string from one file (for example `deploy/compose/csp.txt` or the release Caddyfile itself), and the
two Caddyfiles either import a shared snippet or are checked to carry the same string.

## Code sections
the five files above.

## Acceptance checks
Changing the policy in its one source makes every check follow, or fail where a copy differs.

## Needs
none

## Constraints
The release Caddyfile stays readable on its own for operators.
