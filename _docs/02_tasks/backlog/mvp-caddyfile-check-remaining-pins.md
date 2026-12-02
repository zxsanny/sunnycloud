---
kind: queue-item
order: 600
source: batch 158 review (F5)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-02
scanned:
---
# The MVP Caddyfile check pins the rest of what the live edge relies on

## Problem
`check_mvp_adapted` in `deploy/tests/check-caddyfile.sh` pins routes, the realtime timeout, the CSP, `encode` and the root. It does not
pin the `/s` Referrer-Policy (`no-referrer`), `try_files {path} /index.html`, `tls protocols tls1.3`, the `request_body` size or
`acme_ca`.

## Outcome
Each is an assertion on the adapted JSON, with a seeded copy that fails.

## Code sections
`deploy/tests/check-caddyfile.sh`.

## Acceptance checks
A copy of `Caddyfile.mvp` without any one of them fails the check naming it.

## Needs
none

## Constraints
none
